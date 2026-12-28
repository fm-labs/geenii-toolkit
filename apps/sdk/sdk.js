// Reusable browser adapter. No module is loaded until run() is called.
// Default layout: <root>/sdk/sdk.js next to <root>/modules/<module>/<version>/.
import { moduleInfo, validateOperation } from "./catalog.js";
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
      if (this.#workers.get(module) !== state) return;
      if (data.status) this.onStatus(module, data.status);
      const job = state.pending.get(data.id);
      if (!job) return;
      state.pending.delete(data.id);
      clearTimeout(job.timer);
      if (data.ok) job.resolve(data.result);
      else job.reject(new Error(data.error ?? "Module failed"));
    });
    worker.addEventListener("error", e => {
      if (this.#workers.get(module) === state) this.#stop(module, e.message || "Worker failed", "error");
    });
    worker.addEventListener("messageerror", () => {
      if (this.#workers.get(module) === state) this.#stop(module, "Worker message could not be decoded", "error");
    });
    return state;
  }

  #stop(module, message, status = "idle") {
    const state = this.#workers.get(module);
    if (!state) return;
    this.#workers.delete(module);
    state.worker.terminate();
    for (const job of state.pending.values()) {
      clearTimeout(job.timer);
      job.reject(new Error(message));
    }
    state.pending.clear();
    this.onStatus(module, status);
  }

  async run(module, operation, args, transfer = []) {
    validateOperation(module, operation);
    if (!Array.isArray(args)) throw new Error("args must be an array");
    // Prevent oversized buffer or text arguments before crossing the WASM boundary.
    const first = args[0];
    const size = typeof first === "string" ? new TextEncoder().encode(first).length : first?.byteLength;
    if (!Number.isInteger(size)) throw new Error("First argument must be a string or byte buffer");
    if (size > moduleInfo(module).maxBytes) throw new Error("Input exceeds module byte limit");
    if (module === "text" && typeof first !== "string") throw new Error("Text input must be a string");
    if (module !== "text" && !(first instanceof Uint8Array)) throw new Error("File input must be Uint8Array");
    const state = this.#state(module);
    const id = ++this.#nextId;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => this.#stop(module, "Operation timed out; worker terminated", "error"), this.timeoutMs);
      state.pending.set(id, { resolve, reject, timer });
      try {
        state.worker.postMessage({ id, module, operation, args, baseUrl: this.baseUrl }, transfer);
      } catch (e) {
        clearTimeout(timer);
        state.pending.delete(id);
        reject(e);
      }
    });
  }

  cancel(module) { this.#stop(module, "Operation cancelled"); }
  dispose() {
    for (const module of [...this.#workers.keys()]) this.#stop(module, "Toolkit disposed");
  }
}
