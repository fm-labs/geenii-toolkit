// Public error codes (mcp-implementation-plan.md §8). Guest toolkit-error codes pass through.
export type ErrorCode =
  | "invalid-input" | "unsupported-format" | "unsupported-operation" | "permission-denied"
  | "file-not-found" | "output-exists" | "limit-exceeded" | "malformed-data" | "integrity-error"
  | "encrypted" | "not-found" | "module-unavailable" | "timeout" | "cancelled" | "internal-error";

const GUEST_CODES = new Set<string>([
  "invalid-input", "unsupported-format", "unsupported-operation", "limit-exceeded",
  "malformed-data", "integrity-error", "encrypted", "not-found", "internal-error",
]);

export class ToolError extends Error {
  constructor(readonly code: ErrorCode, message: string, readonly offset?: number) {
    super(message);
    this.name = "ToolError";
  }
}

/** Serializable error shape sent from the worker. */
export interface WireError { code: string; message: string; offset?: number; trap?: boolean }

export function fromWire(e: WireError): ToolError {
  const code = (GUEST_CODES.has(e.code) || e.code === "module-unavailable" ? e.code : "internal-error") as ErrorCode;
  return new ToolError(code, e.message, e.offset);
}

/** MCP tool error result: never a stack trace or host path. */
export function errorResult(e: unknown) {
  const err = e instanceof ToolError ? e : new ToolError("internal-error", "The tool failed unexpectedly.");
  const at = err.offset === undefined ? "" : ` (at byte ${err.offset})`;
  return { isError: true as const, content: [{ type: "text" as const, text: `${err.code}: ${err.message}${at}` }] };
}
