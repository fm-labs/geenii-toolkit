// Error classes the SDK can reject with. `kind` says where a failure came from;
// `code` is the guest's WIT error-code (only for kind "guest" from modules with
// structured errors, e.g. "invalid-input", "limit-exceeded").
//
//   argument   the call did not match the catalog; nothing was sent to a worker
//   load       the module's generated JS/WASM could not be fetched or instantiated
//   guest      the component returned a declared error (WIT result err)
//   trap       the WASM code trapped (a bug or resource exhaustion inside the guest)
//   timeout    the operation exceeded the SDK timeout; the worker was terminated
//   cancelled  cancel()/dispose() terminated the worker
//   worker     the worker crashed or a message could not be transferred
export const ERROR_KINDS = Object.freeze(["argument", "load", "guest", "trap", "timeout", "cancelled", "worker"]);

export class ToolkitError extends Error {
  constructor(message, { kind = "worker", code, offset, module, operation } = {}) {
    super(message);
    this.name = "ToolkitError";
    this.kind = kind;
    if (code !== undefined) this.code = code;
    if (offset !== undefined) this.offset = offset;
    if (module !== undefined) this.module = module;
    if (operation !== undefined) this.operation = operation;
  }
}

/** Plain, cloneable description of an error thrown inside the worker. */
export function serializeError(e, fallbackKind = "worker") {
  // Jco throws ComponentError for a WIT result error; its payload is the WIT error
  // value: a string (starter modules) or a toolkit-error record { code, message, offset }.
  if (e && "payload" in e) {
    const p = e.payload;
    if (typeof p === "string") return { kind: "guest", message: p };
    if (p && typeof p === "object" && typeof p.message === "string") {
      return { kind: "guest", message: p.message, code: typeof p.code === "string" ? p.code : undefined, offset: typeof p.offset === "number" ? p.offset : undefined };
    }
    return { kind: "guest", message: String(p) };
  }
  if (typeof WebAssembly !== "undefined" && e instanceof WebAssembly.RuntimeError) {
    return { kind: "trap", message: "Module trapped: " + e.message };
  }
  if (e instanceof ToolkitError) return { kind: e.kind, message: e.message, code: e.code, offset: e.offset };
  return { kind: fallbackKind, message: typeof e?.message === "string" ? e.message : String(e) };
}
