import { spawnSync } from "node:child_process";
import { mkdirSync, cpSync, rmSync, existsSync, readFileSync, writeFileSync, readdirSync } from "node:fs";
import { createHash } from "node:crypto";
import { join, relative, resolve } from "node:path";
import { homedir } from "node:os";
import { fileURLToPath } from "node:url";
import { MODULES, cratePackage } from "../apps/sdk/catalog.js";
import { checkVersions } from "./versions.mjs";

const root = fileURLToPath(new URL("../", import.meta.url));
process.chdir(root);
// Usage: build.mjs [--all | <module>...]
//   no arguments / --all   every stable module
//   <module>...            exactly these (the only way to build an experimental module)
// pnpm forwards a literal "--" (`pnpm run build -- text`); ignore it.
const requested = process.argv.slice(2).filter(arg => arg !== "--");
const stable = Object.keys(MODULES).filter(name => MODULES[name].status === "stable");
const explicit = requested.filter(arg => arg !== "--all");
if (explicit.length && requested.includes("--all")) {
  console.error("Use either --all or module names, not both.");
  process.exit(2);
}
const names = explicit.length ? [...new Set(explicit)] : stable;
for (const name of names) {
  if (!Object.hasOwn(MODULES, name)) {
    console.error("Unknown module: " + name + "; choose from: " + Object.keys(MODULES).join(", ") + ".");
    process.exit(2);
  }
  if (MODULES[name].status === "blocked") {
    console.error("Module " + name + " is blocked (see docs/IMPLEMENTATION_STATUS.md) and is not built.");
    process.exit(2);
  }
}
// Catalog, WIT package, Cargo package and CLI must agree before anything is built.
const versionProblems = checkVersions(root);
if (versionProblems.length) {
  console.error("Version mismatch:\n  " + versionProblems.join("\n  "));
  process.exit(2);
}
function command(program, args, { capture = false, shell = false, env } = {}) {
  console.log("$ " + program + " " + args.join(" "));
  const result = spawnSync(program, args, {
    encoding: "utf8", stdio: capture ? ["ignore", "pipe", "inherit"] : "inherit", shell,
    env: env ? { ...process.env, ...env } : process.env,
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
  // A rustc that is not rustup's proxy (e.g. Homebrew's, earlier on PATH) ignores
  // rust-toolchain.toml and usually has no wasm32 standard library: say so up front
  // instead of failing with "can't find crate for `core`" in every dependency.
  const libdir = command("rustc", ["--print", "target-libdir", "--target", "wasm32-unknown-unknown"], { capture: true }).trim();
  if (!existsSync(libdir) || !readdirSync(libdir).some(f => f.startsWith("libcore-"))) {
    const which = spawnSync(process.platform === "win32" ? "where" : "which", ["rustc"], { encoding: "utf8" }).stdout.trim().split("\n")[0];
    throw new Error(`rustc (${which}) has no wasm32-unknown-unknown standard library. Use rustup's toolchain ` +
      "(put ~/.cargo/bin first on PATH so rust-toolchain.toml applies) and run: rustup target add wasm32-unknown-unknown");
  }
  command("wasm-tools", ["--version"]);
  // Panic locations embed source paths. Map the machine-specific prefixes (Cargo home with
  // its registry, and this checkout) to fixed ones, so components are identical whoever
  // builds them and do not leak the builder's home directory. Only the wasm32 build gets
  // these flags (CARGO_ENCODED_RUSTFLAGS: \x1f-separated, paths may contain spaces).
  // With the rust-src component installed, std generics instantiated in our crates carry the
  // local sysroot path instead of rustc's usual /rustc/<commit> prefix; map that back too.
  const cargoHome = resolve(process.env.CARGO_HOME || join(homedir(), ".cargo"));
  const sysroot = command("rustc", ["--print", "sysroot"], { capture: true }).trim();
  const commit = /^commit-hash: (\S+)/m.exec(command("rustc", ["-vV"], { capture: true }))?.[1];
  const wasmEnv = {
    CARGO_ENCODED_RUSTFLAGS: [
      "--remap-path-prefix=" + cargoHome + "=/cargo",
      "--remap-path-prefix=" + resolve(root) + "=/toolkit",
      ...(commit ? ["--remap-path-prefix=" + join(sysroot, "lib/rustlib/src/rust") + "=/rustc/" + commit] : []),
    ].join("\x1f"),
  };
  // getrandom (a lopdf dependency) refuses to compile for wasm32-unknown-unknown without a
  // backend. pdf defines a "custom" one fed by the entropy its `encrypt` caller passes
  // (crates/pdf/src/encrypt.rs) instead of importing JS randomness. Only pdf gets the flag,
  // so the other components stay byte-identical.
  const EXTRA_CFG = { pdf: ["--cfg", 'getrandom_backend="custom"'] };
  const moduleEnv = name => !EXTRA_CFG[name] ? wasmEnv
    : { CARGO_ENCODED_RUSTFLAGS: [wasmEnv.CARGO_ENCODED_RUSTFLAGS, ...EXTRA_CFG[name]].join("\x1f") };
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
    const pkg = cratePackage(name);
    const core = join("target", "wasm32-unknown-unknown", "release", pkg.replaceAll("-", "_") + ".wasm");
    command("cargo", ["build", "--release", "--target", "wasm32-unknown-unknown", "-p", pkg], { env: moduleEnv(name) });
    // Stage first; do not destroy a previous working release if Jco fails.
    const stage = join("dist", ".stage-" + name);
    rmSync(stage, { recursive: true, force: true });
    const stageComponent = join(stage, "component");
    const stageWeb = join(stage, "web");
    mkdirSync(stageComponent, { recursive: true });
    mkdirSync(stageWeb, { recursive: true });
    const stagedWasm = join(stageComponent, name + ".wasm");
    // The "name" section (function names for stack traces) contains Cargo's crate hashes,
    // which depend on the build host; without it, Linux, macOS and Docker builds are
    // byte-identical (and ~10% smaller). Panic messages keep their text and file:line.
    // TOOLKIT_KEEP_NAMES=1 keeps the names for debugging.
    let coreInput = core;
    if (process.env.TOOLKIT_KEEP_NAMES !== "1") {
      coreInput = join(stage, name + ".core-stripped.wasm");
      command("wasm-tools", ["strip", "--delete", "name", core, "-o", coreInput]);
    }
    command("wasm-tools", ["component", "new", coreInput, "-o", stagedWasm]);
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
    modules[name] = { version, status: MODULES[name].status, component: relative("dist", component).replaceAll("\\", "/"), ...checksum(component), browserEntry: entry, browser };
    browserModules[name] = { version, status: MODULES[name].status, entry, files: browser };
  }
  mkdirSync("dist/web/modules", { recursive: true });
  writeFileSync("dist/manifest.json", JSON.stringify({ schema: 1, modules }, null, 2) + "\n");
  writeFileSync("dist/web/modules/manifest.json", JSON.stringify({ schema: 1, modules: browserModules }, null, 2) + "\n");
  console.log("Done. pnpm dev serves the microapps from dist/web; cargo run -p toolkit-cli -- --help runs the CLI.");
} catch (error) {
  console.error("Build failed: " + error.message);
  process.exitCode = 1;
}
