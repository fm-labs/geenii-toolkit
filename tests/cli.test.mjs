// End-to-end tests against the native Wasmtime host (not native Rust functions).
import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, existsSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
const root = fileURLToPath(new URL("../", import.meta.url));
const binary = process.env.TOOLKIT_BIN || join(root, "target", "release", process.platform === "win32" ? "toolkit.exe" : "toolkit");
const components = join(root, "dist", "components");
const fixture = join(root, "examples", "sample.png");
function run(...args) {
  assert.ok(existsSync(binary), "Build CLI first: cargo build --release -p toolkit-cli");
  return execFileSync(binary, ["--components", components, ...args], { encoding: "utf8" });
}
test("text analysis and file inspection use canonical components", () => {
  const a = JSON.parse(run("text", "analyze", join(root, "examples", "sample.txt"), "--top", "3"));
  assert.equal(a.topWords.length, 3);
  assert.ok(a.words > 3);
  const i = JSON.parse(run("inspect", "file", fixture));
  assert.equal(i.kind, "png");
  assert.match(i.sha256, /^[0-9a-f]{64}$/);
});
test("stdin and result errors", () => {
  const normal = execFileSync(binary, ["--components", components, "text", "normalize", "-", "--form", "nfc"], { input: "e\u0301", encoding: "utf8" });
  assert.equal(normal, "é");
  const r = spawnSync(binary, ["--components", components, "text", "analyze", "-", "--top", "101"], { input: "a", encoding: "utf8" });
  assert.notEqual(r.status, 0);
});
test("binary stdout carries only image bytes; diagnostics go to stderr", () => {
  const r = spawnSync(binary, ["--components", components, "image", "convert", fixture, "--format", "webp", "-o", "-"]);
  assert.equal(r.status, 0, r.stderr.toString());
  assert.equal(r.stdout.subarray(0, 4).toString("latin1"), "RIFF");
  assert.equal(r.stdout.subarray(8, 12).toString("latin1"), "WEBP");
  assert.equal(r.stderr.length, 0);
});
test("missing input and unknown component directory fail with a message", () => {
  const missing = spawnSync(binary, ["--components", components, "inspect", "file", join(root, "examples", "does-not-exist")], { encoding: "utf8" });
  assert.notEqual(missing.status, 0);
  assert.equal(missing.stdout, "");
  assert.match(missing.stderr, /^toolkit: /);
  const noComponents = spawnSync(binary, ["--components", join(root, "examples"), "text", "analyze", "-"], { input: "a", encoding: "utf8" });
  assert.notEqual(noComponents.status, 0);
  assert.match(noComponents.stderr, /build it with/);
});
test("convert and resize outputs are inspected by the same component", () => {
  const dir = mkdtempSync(join(tmpdir(), "toolkit-"));
  try {
    const webp = join(dir, "test.webp");
    run("image", "convert", fixture, "--format", "webp", "-o", webp);
    assert.deepEqual(JSON.parse(run("image", "info", webp)), { width: 64, height: 40, format: "webp" });
    const resized = join(dir, "resize.png");
    run("image", "resize", webp, "--width", "32", "--height", "20", "--format", "png", "-o", resized);
    assert.deepEqual(JSON.parse(run("image", "info", resized)), { width: 32, height: 20, format: "png" });
    const collision = spawnSync(binary, ["--components", components, "image", "convert", fixture, "--format", "webp", "-o", webp], { encoding: "utf8" });
    assert.notEqual(collision.status, 0);
    assert.ok(existsSync(webp));
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
