// Diagnostics go to stderr only: stdout carries MCP messages exclusively.
export const LEVELS = ["error", "info", "debug"] as const;
export type LogLevel = (typeof LEVELS)[number];
let current: LogLevel = "error";
export function setLogLevel(level: LogLevel) { current = level; }
export function log(level: LogLevel, message: string) {
  if (LEVELS.indexOf(level) <= LEVELS.indexOf(current)) process.stderr.write(`geenii-toolkit-mcp ${level}: ${message}\n`);
}
