// Lazy worker runtime: a module's worker starts on its first call, runs one job at a time,
// and is terminated on timeout, cancellation or trap (then recreated on the next call).
import { Worker } from "node:worker_threads";
import { MODULES, type ModuleId, type Operations } from "./catalog.js";
import { ToolError, fromWire } from "./errors.js";
import { log } from "./log.js";
import type { Reply } from "./worker.js";

const LOAD_TIMEOUT_MS = 30_000;
const MAX_QUEUE = 16;

interface Pending {
  op: string;
  args: unknown[];
  transfer: ArrayBuffer[];
  signal?: AbortSignal;
  resolve(value: unknown): void;
  reject(error: unknown): void;
}

interface Slot {
  worker: Worker | null;
  ready: Promise<Worker> | null;
  queue: Pending[];
  busy: boolean;
}

export class ModuleRuntime {
  private slots = new Map<ModuleId, Slot>();
  private nextId = 1;
  private disposed = false;

  constructor(private timeoutMs: number) {}

  /** Modules whose worker is currently running (for tests and diagnostics). */
  loaded(): ModuleId[] {
    return [...this.slots].filter(([, s]) => s.worker).map(([m]) => m);
  }

  run<M extends ModuleId, O extends keyof Operations[M] & string>(
    module: M, op: O, args: Operations[M][O] & unknown[],
    options: { signal?: AbortSignal; transfer?: ArrayBuffer[] } = {},
  ): Promise<unknown> {
    if (this.disposed) return Promise.reject(new ToolError("cancelled", "The server is shutting down."));
    if (options.signal?.aborted) return Promise.reject(new ToolError("cancelled", "The request was cancelled."));
    let slot = this.slots.get(module);
    if (!slot) this.slots.set(module, slot = { worker: null, ready: null, queue: [], busy: false });
    if (slot.queue.length >= MAX_QUEUE) return Promise.reject(new ToolError("limit-exceeded", "Too many requests are waiting for this module."));
    return new Promise((resolve, reject) => {
      slot.queue.push({ op, args, transfer: options.transfer ?? [], signal: options.signal, resolve, reject });
      void this.pump(module, slot);
    });
  }

  private start(module: ModuleId, slot: Slot): Promise<Worker> {
    const { version } = MODULES[module];
    log("debug", `starting worker for ${module}@${version}`);
    const worker = new Worker(new URL("./worker.js", import.meta.url), { workerData: { module } });
    worker.unref(); // never keeps the process alive after stdin closes
    slot.worker = worker;
    return slot.ready = new Promise<Worker>((resolve, reject) => {
      const timer = setTimeout(() => fail("The module took too long to load."), LOAD_TIMEOUT_MS);
      const fail = (message: string) => {
        clearTimeout(timer);
        this.reset(slot, worker);
        reject(new ToolError("module-unavailable", message));
      };
      worker.once("message", (m: Reply) => {
        clearTimeout(timer);
        if (m.type === "ready") {
          log("info", `loaded ${module}@${version}`);
          resolve(worker);
        } else fail(`The ${module} module is not available.`);
      });
      worker.once("error", () => fail(`The ${module} module failed to start.`));
    });
  }

  private reset(slot: Slot, worker: Worker) {
    if (slot.worker !== worker) return;
    slot.worker = null;
    slot.ready = null;
    void worker.terminate();
  }

  private async pump(module: ModuleId, slot: Slot): Promise<void> {
    if (slot.busy) return;
    const job = slot.queue.shift();
    if (!job) return;
    slot.busy = true;
    try {
      if (job.signal?.aborted) throw new ToolError("cancelled", "The request was cancelled.");
      const worker = await (slot.ready ?? this.start(module, slot));
      job.resolve(await this.exec(slot, worker, job));
    } catch (e) {
      job.reject(e);
    } finally {
      slot.busy = false;
      void this.pump(module, slot);
    }
  }

  private exec(slot: Slot, worker: Worker, job: Pending): Promise<unknown> {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      const done = () => {
        clearTimeout(timer);
        job.signal?.removeEventListener("abort", onAbort);
        worker.off("message", onMessage);
        worker.off("exit", onExit);
      };
      // Stop the computation: terminating is the only way to interrupt synchronous WASM.
      const kill = (error: ToolError) => {
        done();
        this.reset(slot, worker);
        reject(error);
      };
      const timer = setTimeout(() => kill(new ToolError("timeout", `The operation exceeded ${this.timeoutMs} ms.`)), this.timeoutMs);
      const onAbort = () => kill(new ToolError("cancelled", "The request was cancelled."));
      const onExit = () => kill(new ToolError("internal-error", "The module stopped unexpectedly."));
      const onMessage = (m: Reply) => {
        if ((m.type !== "result" && m.type !== "error") || m.id !== id) return; // stale or unrelated
        done();
        if (m.type === "result") return resolve(m.value);
        if (m.error.trap) this.reset(slot, worker);
        reject(fromWire(m.error));
      };
      job.signal?.addEventListener("abort", onAbort, { once: true });
      worker.on("message", onMessage);
      worker.once("exit", onExit);
      worker.postMessage({ id, op: job.op, args: job.args }, job.transfer);
    });
  }

  async dispose(): Promise<void> {
    this.disposed = true;
    for (const slot of this.slots.values()) {
      for (const job of slot.queue.splice(0)) job.reject(new ToolError("cancelled", "The server is shutting down."));
      if (slot.worker) this.reset(slot, slot.worker);
    }
  }
}
