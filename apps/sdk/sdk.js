// Reusable browser adapter. No module is loaded until run() is called.
// Default layout: <root>/sdk/sdk.js next to <root>/modules/<module>/<version>/.
import { moduleInfo, validateArgs } from "./catalog.js";
import { ToolkitError } from "./errors.js";
export { ToolkitError, ERROR_KINDS } from "./errors.js";

const defaultWorker = () => new Worker(new URL("./module-worker.js", import.meta.url), { type: "module" });

export class Toolkit {
  #workers = new Map();
  #nextId = 0;
  constructor({
    baseUrl = new URL("../modules/", import.meta.url),
    timeoutMs = 60_000,
    workerFactory = defaultWorker,
    onStatus = () => {},
  } = {}) {
    this.baseUrl = new URL(baseUrl, import.meta.url).href;
    if (!this.baseUrl.endsWith("/")) throw new Error("baseUrl must end with /");
    if (!Number.isFinite(timeoutMs) || timeoutMs <= 0) throw new Error("Invalid timeout");
    this.timeoutMs = timeoutMs;
    this.workerFactory = workerFactory;
    this.onStatus = onStatus;
  }

  #state(module) {
    moduleInfo(module);
    if (this.#workers.has(module)) return this.#workers.get(module);
    const worker = this.workerFactory();
    const state = { worker, pending: new Map() };
    this.#workers.set(module, state);
    worker.addEventListener("message", ({ data }) => {
      // Messages from a worker that was already replaced are ignored.
      if (this.#workers.get(module) !== state) return;
      if (data.status) this.onStatus(module, data.status);
      const job = state.pending.get(data.id);
      if (!job) return;
      state.pending.delete(data.id);
      clearTimeout(job.timer);
      if (data.ok) job.resolve(data.result);
      else {
        // Older workers sent a plain string.
        const e = typeof data.error === "string" ? { message: data.error } : data.error ?? {};
        job.reject(new ToolkitError(e.message ?? "Module failed", {
          kind: e.kind ?? "worker", code: e.code, offset: e.offset, module, operation: job.operation,
        }));
      }
    });
    worker.addEventListener("error", e => {
      if (this.#workers.get(module) === state) this.#stop(module, e.message || "Worker failed", "error", "worker");
    });
    worker.addEventListener("messageerror", () => {
      if (this.#workers.get(module) === state) this.#stop(module, "Worker message could not be decoded", "error", "worker");
    });
    return state;
  }

  #stop(module, message, status = "idle", kind = "cancelled") {
    const state = this.#workers.get(module);
    if (!state) return;
    this.#workers.delete(module);
    state.worker.terminate();
    for (const job of state.pending.values()) {
      clearTimeout(job.timer);
      job.reject(new ToolkitError(message, { kind, module, operation: job.operation }));
    }
    state.pending.clear();
    this.onStatus(module, status);
  }

  /**
   * Run one WIT operation. All arguments are checked against the catalog (types,
   * ranges, enum values and the module's total input byte limit) before a worker
   * starts. Buffers listed in `transfer` are detached from the caller.
   */
  async run(module, operation, args, transfer = []) {
    try { validateArgs(module, operation, args); }
    catch (e) { throw new ToolkitError(e.message, { kind: "argument", module, operation }); }
    const state = this.#state(module);
    const id = ++this.#nextId;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => this.#stop(module, "Operation timed out; worker terminated", "error", "timeout"), this.timeoutMs);
      state.pending.set(id, { resolve, reject, timer, operation });
      try {
        state.worker.postMessage({ id, module, operation, args, baseUrl: this.baseUrl }, [...new Set(transfer)]);
      } catch (e) {
        clearTimeout(timer);
        state.pending.delete(id);
        reject(new ToolkitError(e.message, { kind: "worker", module, operation }));
      }
    });
  }

  cancel(module) { this.#stop(module, "Operation cancelled"); }
  dispose() {
    for (const module of [...this.#workers.keys()]) this.#stop(module, "Toolkit disposed");
  }
}
