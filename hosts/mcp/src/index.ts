#!/usr/bin/env node
// Entry point: validate flags, then serve MCP on stdio. Nothing but MCP messages is
// written to stdout once serving starts.
import { serveStdio } from "@modelcontextprotocol/server/stdio";
import { HELP, VERSION, UsageError, parseConfig } from "./config.js";
import { Roots } from "./filesystem.js";
import { log, setLogLevel } from "./log.js";
import { ModuleRuntime } from "./runtime.js";
import { createServer } from "./server.js";

let parsed;
let roots: Roots;
try {
  parsed = parseConfig(process.argv.slice(2));
  if (parsed === "help") { process.stdout.write(HELP); process.exit(0); }
  if (parsed === "version") { process.stdout.write(VERSION + "\n"); process.exit(0); }
  roots = new Roots(parsed.roots);
} catch (e) {
  process.stderr.write(`geenii-toolkit-mcp: ${(e as Error).message}\n${e instanceof UsageError ? "Run with --help for usage.\n" : ""}`);
  process.exit(2);
}
const config = parsed;
setLogLevel(config.logLevel);
const runtime = new ModuleRuntime(config.timeoutMs);
log("info", `serving on stdio; modules: ${config.modules.join(", ")}; roots: ${roots.dirs.length}`);

const handle = serveStdio(() => createServer(config, runtime, roots), {
  onerror: e => log("error", e.message),
});
const shutdown = async () => {
  await runtime.dispose();
  await handle.close();
  process.exit(0);
};
process.on("SIGINT", shutdown);
process.on("SIGTERM", shutdown);
process.stdin.on("end", () => void runtime.dispose());
