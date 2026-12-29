import { readdirSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { join } from "node:path";
function files(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap(e =>
    e.isDirectory() ? files(join(dir, e.name)) : /\.m?js$/.test(e.name) ? [join(dir, e.name)] : []);
}
for (const file of ["apps", "scripts", "tests", "hosts/mcp/tests"].flatMap(files)) {
  const r = spawnSync(process.execPath, ["--check", file], { stdio: "inherit" });
  if (r.status !== 0) process.exit(1);
  console.log("Syntax OK: " + file);
}
