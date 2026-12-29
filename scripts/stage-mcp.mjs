// Stages the MCP proof of concept as npm tarballs, the way a release would publish it:
//   dist/npm/fm-labs-geenii-toolkit-<module>-<version>.tgz   one per module (Jco output)
//   dist/npm/fm-labs-geenii-toolkit-mcp-<version>.tgz        the MCP host (compiled TypeScript)
// Needs `pnpm run build` (modules) and `pnpm --dir hosts/mcp install` first.
// Usage: node scripts/stage-mcp.mjs
import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { MODULES as WEB_MODULES } from "../apps/sdk/catalog.js";

const root = fileURLToPath(new URL("../", import.meta.url));
process.chdir(root);
const mcpDir = join(root, "hosts/mcp");
const out = join(root, "dist/npm");
const stage = join(out, "stage");

function run(cmd, args, cwd = root) {
  const r = spawnSync(cmd, args, { cwd, stdio: ["ignore", "pipe", "inherit"], encoding: "utf8" });
  if (r.status !== 0) {
    console.error(`${cmd} ${args.join(" ")} failed`);
    process.exit(1);
  }
  return r.stdout;
}

// 1. Compile the host, then read its module catalog (the compiled one is plain JS).
run("pnpm", ["run", "build"], mcpDir);
const { MODULES } = await import(pathToFileURL(join(mcpDir, "dist/catalog.js")).href);

rmSync(out, { recursive: true, force: true });
mkdirSync(stage, { recursive: true });
const hostManifest = JSON.parse(readFileSync(join(mcpDir, "package.json"), "utf8"));
const moduleDeps = {};

// 2. One package per module, from the versioned Jco output in dist/web/modules.
for (const [id, { version, package: name }] of Object.entries(MODULES)) {
  if (WEB_MODULES[id]?.version !== version) {
    console.error(`hosts/mcp/src/catalog.ts has ${id}@${version}, apps/sdk/catalog.js has ${WEB_MODULES[id]?.version}`);
    process.exit(1);
  }
  const src = join(root, "dist/web/modules", id, version);
  if (!existsSync(join(src, `${id}.js`))) {
    console.error(`Missing ${src}; run pnpm run build ${id} first.`);
    process.exit(1);
  }
  const dir = join(stage, id);
  cpSync(src, dir, { recursive: true });
  writeFileSync(join(dir, "package.json"), JSON.stringify({
    name, version,
    description: `geenii-toolkit ${id} module: Jco-generated ES module and core WebAssembly (no imports).`,
    type: "module",
    private: true,
    license: hostManifest.license,
    exports: { ".": { types: `./${id}.d.ts`, import: `./${id}.js` } },
    files: readdirSync(dir).filter(f => f !== "package.json"),
  }, null, 2) + "\n");
  moduleDeps[name] = version;
}

// 3. The host package: compiled dist/ plus a manifest pinned to the exact module versions.
const hostDir = join(stage, "mcp");
cpSync(join(mcpDir, "dist"), join(hostDir, "dist"), { recursive: true });
const { devDependencies: _dev, scripts: _scripts, ...manifest } = hostManifest;
manifest.dependencies = { ...hostManifest.dependencies, ...moduleDeps };
writeFileSync(join(hostDir, "package.json"), JSON.stringify(manifest, null, 2) + "\n");

// 4. Pack everything.
for (const dir of [...Object.keys(MODULES), "mcp"]) {
  const file = run("npm", ["pack", "--silent", "--pack-destination", out, join(stage, dir)]).trim().split("\n").pop();
  console.log("dist/npm/" + file);
}
rmSync(stage, { recursive: true, force: true });
