// One worker per module. Imports exactly one allowlisted Jco package, then runs one
// operation per message. Errors are reduced to a serializable shape.
import { parentPort, workerData } from "node:worker_threads";
import { OPERATIONS, isModuleId, type ModuleId } from "./catalog.js";
import type { WireError } from "./errors.js";

const LOADERS = {
  text: () => import("@fm-labs/geenii-toolkit-text"),
  markdown: () => import("@fm-labs/geenii-toolkit-markdown"),
  hash: () => import("@fm-labs/geenii-toolkit-hash"),
  base64: () => import("@fm-labs/geenii-toolkit-base64"),
} satisfies Record<ModuleId, () => Promise<{ api: Record<string, (...args: unknown[]) => unknown> }>>;

export interface Job { id: number; op: string; args: unknown[] }
export type Reply =
  | { type: "ready" }
  | { type: "load-error"; message: string }
  | { type: "result"; id: number; value: unknown }
  | { type: "error"; id: number; error: WireError };

const port = parentPort!;
const moduleId: string = workerData.module;

function toWire(e: unknown): WireError {
  // Jco throws ComponentError with the WIT error value as `payload`.
  const payload = (e as { payload?: unknown } | null)?.payload;
  if (payload && typeof payload === "object" && "code" in payload) {
    const p = payload as { code: string; message: string; offset?: number };
    return { code: p.code, message: p.message, ...(p.offset === undefined ? {} : { offset: p.offset }) };
  }
  if (typeof payload === "string") return { code: "internal-error", message: payload };
  // A trap (RuntimeError) leaves the instance unusable: the host replaces the worker.
  if (e instanceof WebAssembly.RuntimeError) return { code: "internal-error", message: "The module stopped with an error (trap).", trap: true };
  return { code: "internal-error", message: "The module could not complete the request.", trap: true };
}

if (!isModuleId(moduleId)) {
  port.postMessage({ type: "load-error", message: "unknown module" } satisfies Reply);
} else {
  try {
    const { api } = await LOADERS[moduleId]();
    const allowed = new Set<string>(OPERATIONS[moduleId] as readonly string[]);
    port.on("message", ({ id, op, args }: Job) => {
      let reply: Reply;
      if (!allowed.has(op) || typeof api[op] !== "function") {
        reply = { type: "error", id, error: { code: "unsupported-operation", message: "Unknown operation." } };
      } else {
        try {
          reply = { type: "result", id, value: api[op](...args) };
        } catch (e) {
          reply = { type: "error", id, error: toWire(e) };
        }
      }
      port.postMessage(reply);
    });
    port.postMessage({ type: "ready" } satisfies Reply);
  } catch {
    port.postMessage({ type: "load-error", message: "module package missing or invalid" } satisfies Reply);
  }
}
