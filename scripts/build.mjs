import { spawnSync } from "node:child_process";
import { mkdirSync, cpSync, rmSync, existsSync, readFileSync, writeFileSync, readdirSync } from "node:fs";
import { createHash } from "node:crypto";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { MODULES } from "../apps/sdk/catalog.js";

const root = fileURLToPath(new URL("../", import.meta.url));
process.chdir(root);
// pnpm forwards a literal "--" (`pnpm run build -- text`); ignore it.
const requested = process.argv.slice(2).filter(arg => arg !== "--");
const names = requested.length ? [...new Set(requested)] : Object.keys(MODULES);
for (const name of names) if (!Object.hasOwn(MODULES, name)) {
  console.error("Unknown module: " + name + "; choose text, inspect or image.");
  process.exit(2);
}
function command(program, args, { capture = false, shell = false } = {}) {
  console.log("$ " + program + " " + args.join(" "));
  const result = spawnSync(program, args, {
    encoding: "utf8", stdio: capture ? ["ignore", "pipe", "inherit"] : "inherit", shell,
  });
  if (result.error) throw new Error(program + ": " + result.error.message + ". See README prerequisites.");
  if (result.status !== 0) throw new Error(program + " failed (exit " + result.status + ")");
  return result.stdout;
}
function checksum(file) {
  const data = readFileSync(file);
  return { bytes: data.length, sha256: createHash("sha256").update(data).digest("hex") };
}
function filesIn(dir) {
  return readdirSync(dir, { withFileTypes: true })
    .flatMap(e => e.isDirectory() ? filesIn(join(dir, e.name)) : [join(dir, e.name)]);
}
try {
  // Ensure tools exist before mutating distribution directories.
  command("cargo", ["--version"]);
  command("wasm-tools", ["--version"]);
  const jco = process.platform === "win32" ? "jco.cmd" : "jco";
  const jcoOpts = { shell: process.platform === "win32" };
  command(jco, ["--version"], jcoOpts);
  // Refresh the static shell (launcher, microapps, sdk, shared) but keep built modules.
  mkdirSync("dist/web", { recursive: true });
  for (const entry of readdirSync("dist/web")) {
    if (entry !== "modules") rmSync(join("dist/web", entry), { recursive: true, force: true });
  }
  cpSync("apps", "dist/web", { recursive: true });
  // Keep the Cargo target location deterministic.
  process.env.CARGO_TARGET_DIR = join(root, "target");
  for (const name of names) {
    const { version } = MODULES[name];
    const componentDir = join("dist", "components", name, version);
    const webDir = join("dist", "web", "modules", name, version);
    const component = join(componentDir, name + ".wasm");
    const core = join("target", "wasm32-unknown-unknown", "release", "toolkit_" + name + ".wasm");
    command("cargo", ["build", "--release", "--target", "wasm32-unknown-unknown", "-p", "toolkit-" + name]);
    // Stage first; do not destroy a previous working release if Jco fails.
    const stage = join("dist", ".stage-" + name);
    rmSync(stage, { recursive: true, force: true });
    const stageComponent = join(stage, "component");
    const stageWeb = join(stage, "web");
    mkdirSync(stageComponent, { recursive: true });
    mkdirSync(stageWeb, { recursive: true });
    const stagedWasm = join(stageComponent, name + ".wasm");
    command("wasm-tools", ["component", "new", core, "-o", stagedWasm]);
    command("wasm-tools", ["validate", stagedWasm]);
    const wit = command("wasm-tools", ["component", "wit", stagedWasm], { capture: true });
    if (/^\s*import\s/m.test(wit)) throw new Error(name + " unexpectedly imports host capabilities");
    writeFileSync(join(stageComponent, "contract.wit"), wit);
    command(jco, ["transpile", stagedWasm, "--name", name, "-o", stageWeb], jcoOpts);
    if (!existsSync(join(stageWeb, name + ".js"))) throw new Error("Missing generated entrypoint");
    // Make each browser directory independently consumable as an npm tarball.
    const entrypoint = { import: "./" + name + ".js" };
    if (existsSync(join(stageWeb, name + ".d.ts"))) entrypoint.types = "./" + name + ".d.ts";
    writeFileSync(join(stageWeb, "package.json"), JSON.stringify({
      name: "@fm-labs/toolkit-" + name, version, private: true, type: "module",
      description: "Toolkit " + name + " browser component bindings",
      exports: { ".": entrypoint },
    }, null, 2) + "\n");
    rmSync(componentDir, { recursive: true, force: true });
    rmSync(webDir, { recursive: true, force: true });
    mkdirSync(componentDir, { recursive: true });
    mkdirSync(webDir, { recursive: true });
    cpSync(stageComponent, componentDir, { recursive: true });
    cpSync(stageWeb, webDir, { recursive: true });
    rmSync(stage, { recursive: true, force: true });
    console.log("Built " + component + " (" + checksum(component).bytes + " bytes)");
  }
  const modules = {};
  const browserModules = {};
  for (const [name, { version }] of Object.entries(MODULES)) {
    const component = join("dist", "components", name, version, name + ".wasm");
    const browserRoot = join("dist", "web", "modules");
    const dir = join(browserRoot, name, version);
    if (!existsSync(component) || !existsSync(join(dir, name + ".js"))) continue;
    const browser = Object.fromEntries(filesIn(dir).sort().map(file => [
      relative(browserRoot, file).replaceAll("\\", "/"), checksum(file),
    ]));
    const entry = name + "/" + version + "/" + name + ".js";
    modules[name] = { version, component: relative("dist", component).replaceAll("\\", "/"), ...checksum(component), browserEntry: entry, browser };
    browserModules[name] = { version, entry, files: browser };
  }
  mkdirSync("dist/web/modules", { recursive: true });
  writeFileSync("dist/manifest.json", JSON.stringify({ schema: 1, modules }, null, 2) + "\n");
  writeFileSync("dist/web/modules/manifest.json", JSON.stringify({ schema: 1, modules: browserModules }, null, 2) + "\n");
  console.log("Done. pnpm dev serves the microapps from dist/web; cargo run -p toolkit-cli -- --help runs the CLI.");
} catch (error) {
  console.error("Build failed: " + error.message);
  process.exitCode = 1;
}
