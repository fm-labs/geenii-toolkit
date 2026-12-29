import { parseArgs } from "node:util";
import { MODULE_IDS, isModuleId, type ModuleId } from "./catalog.js";
import { LEVELS, type LogLevel } from "./log.js";

export const VERSION = "0.1.0";
export const MAX_TIMEOUT_MS = 60_000;

export interface Config {
  modules: ModuleId[];
  roots: string[];
  timeoutMs: number;
  logLevel: LogLevel;
}

export const HELP = `geenii-toolkit-mcp ${VERSION} — local MCP server (stdio) for geenii-toolkit WebAssembly modules

Usage: geenii-toolkit-mcp [options]

  --modules <list>     Comma-separated modules to expose (default: all): ${MODULE_IDS.join(", ")}
  --root <dir>         Directory whose files the file tools may read (repeatable).
                       Without --root, no file tools are offered.
  --timeout-ms <n>     Per-operation time limit, 1-${MAX_TIMEOUT_MS} (default 30000)
  --log-level <level>  ${LEVELS.join(" | ")} (default error); logs go to stderr
  --help, --version
`;

export class UsageError extends Error {}

export function parseConfig(argv: string[]): Config | "help" | "version" {
  let values;
  try {
    ({ values } = parseArgs({
      args: argv,
      strict: true,
      allowPositionals: false,
      options: {
        modules: { type: "string" },
        root: { type: "string", multiple: true },
        "timeout-ms": { type: "string" },
        "log-level": { type: "string" },
        help: { type: "boolean" },
        version: { type: "boolean" },
      },
    }));
  } catch (e) {
    throw new UsageError((e as Error).message);
  }
  if (values.help) return "help";
  if (values.version) return "version";

  let modules: ModuleId[] = [...MODULE_IDS];
  if (values.modules !== undefined) {
    const names = values.modules.split(",").map(s => s.trim()).filter(Boolean);
    if (!names.length) throw new UsageError("--modules needs at least one module");
    for (const name of names) if (!isModuleId(name)) throw new UsageError(`Unknown module: ${name} (available: ${MODULE_IDS.join(", ")})`);
    modules = [...new Set(names)] as ModuleId[];
  }
  let timeoutMs = 30_000;
  if (values["timeout-ms"] !== undefined) {
    timeoutMs = Number(values["timeout-ms"]);
    if (!Number.isInteger(timeoutMs) || timeoutMs < 1 || timeoutMs > MAX_TIMEOUT_MS) throw new UsageError(`--timeout-ms must be an integer from 1 to ${MAX_TIMEOUT_MS}`);
  }
  const logLevel = (values["log-level"] ?? "error") as LogLevel;
  if (!LEVELS.includes(logLevel)) throw new UsageError(`--log-level must be one of ${LEVELS.join(", ")}`);
  return { modules, roots: values.root ?? [], timeoutMs, logLevel };
}
