import test from "node:test";
import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { Toolkit, ToolkitError } from "../apps/sdk/sdk.js";
import { MODULES, moduleURL, validateOperation, validateArgs, utf8Length } from "../apps/sdk/catalog.js";
import { serializeError } from "../apps/sdk/errors.js";
import { checkVersions } from "../scripts/versions.mjs";

// Test double verifies message routing, lazy creation and failure handling ONLY.
// Real component output is covered by components.test.mjs after building.
class MockWorker {
  listeners = new Map();
  messages = [];
  terminated = false;
  addEventListener(name, fn) { this.listeners.set(name, fn); }
  postMessage(data, transfer) { this.messages.push({ data, transfer }); }
  emit(data) { this.listeners.get("message")?.({ data }); }
  terminate() { this.terminated = true; }
}
function harness(options = {}) {
  const workers = [], statuses = [];
  const toolkit = new Toolkit({
    workerFactory: () => { const w = new MockWorker(); workers.push(w); return w; },
    onStatus: (...a) => statuses.push(a),
    ...options,
  });
  return { toolkit, workers, statuses };
}
test("module URLs are pinned, paths validated", () => {
  assert.equal(moduleURL("https://cdn.example/modules/", "text").href, "https://cdn.example/modules/text/0.2.0/text.js");
  assert.throws(() => moduleURL("https://cdn.example/modules/", "../secret"));
  assert.throws(() => moduleURL("https://cdn.example/modules", "text"));
  assert.throws(() => validateOperation("text", "convert"));
});
test("no workers until first run; same module reused; other modules stay unloaded", async () => {
  const { toolkit, workers, statuses } = harness();
  assert.equal(workers.length, 0);
  const a = toolkit.run("text", "analyze", ["hello", 3]);
  assert.equal(workers.length, 1);
  const first = workers[0].messages[0].data;
  assert.equal(first.module, "text");
  assert.equal(first.operation, "analyze");
  workers[0].emit({ status: "loading" });
  workers[0].emit({ status: "ready" });
  workers[0].emit({ id: first.id, ok: true, result: { words: 1 } });
  assert.deepEqual(await a, { words: 1 });
  assert.deepEqual(statuses, [["text", "loading"], ["text", "ready"]]);
  const b = toolkit.run("text", "normalize", ["é", "nfc"]);
  assert.equal(workers.length, 1);
  workers[0].emit({ id: workers[0].messages[1].data.id, ok: true, result: "é" });
  assert.equal(await b, "é");
  const input = new Uint8Array([0x61]);
  const c = toolkit.run("inspect", "file", [input], [input.buffer]);
  assert.equal(workers.length, 2);
  assert.deepEqual(workers[1].messages[0].transfer, [input.buffer]);
  workers[1].emit({ id: workers[1].messages[0].data.id, ok: true, result: { kind: "text" } });
  assert.deepEqual(await c, { kind: "text" });
  toolkit.dispose();
  assert.ok(workers.every(w => w.terminated));
});
test("cancel rejects an outstanding request and permits retry", async () => {
  const { toolkit, workers } = harness();
  const a = toolkit.run("image", "probe", [new Uint8Array([1])]);
  toolkit.cancel("image");
  await assert.rejects(a, /cancelled/);
  assert.equal(workers[0].terminated, true);
  const b = toolkit.run("image", "probe", [new Uint8Array([1])]);
  workers[1].emit({ id: workers[1].messages[0].data.id, ok: false, error: "bad image" });
  await assert.rejects(b, /bad image/);
  toolkit.dispose();
});
test("timeout terminates worker", async () => {
  const { toolkit, workers } = harness({ timeoutMs: 20 });
  await assert.rejects(toolkit.run("text", "analyze", ["a", 1]), /timed out/);
  assert.equal(workers[0].terminated, true);
});
test("malformed operations and oversized input are rejected without starting workers", async () => {
  const { toolkit, workers } = harness();
  await assert.rejects(toolkit.run("inspect", "analyze", [new Uint8Array()]), /Unknown operation/);
  await assert.rejects(toolkit.run("text", "analyze", ["a".repeat(MODULES.text.maxBytes + 1), 1]), /byte limit/);
  await assert.rejects(toolkit.run("image", "probe", ["bad"]), /Uint8Array/);
  // Every argument is checked, not only the first.
  await assert.rejects(toolkit.run("text", "analyze", ["a", 101]), e => e instanceof ToolkitError && e.kind === "argument" && /top/.test(e.message));
  await assert.rejects(toolkit.run("image", "convert", [new Uint8Array(1), "gif", 85]), /target must be one of/);
  await assert.rejects(toolkit.run("image", "resize", [new Uint8Array(1), 10, 10.5, "png", 85]), /height/);
  await assert.rejects(toolkit.run("hash", "digestMany", [new Uint8Array(1), ["sha256", "md5"]]), /algorithms\[1\]/);
  await assert.rejects(toolkit.run("hash", "verify", [new Uint8Array(1), "sha256"]), /takes 3 arguments/);
  assert.equal(workers.length, 0);
});
test("validateArgs: totals across arguments, records, lists and optional fields", () => {
  assert.equal(utf8Length("aé€😀"), 1 + 2 + 3 + 4);
  assert.equal(utf8Length("\ud800"), 3); // lone surrogate → U+FFFD
  assert.equal(validateArgs("hash", "verify", [new Uint8Array(10), "sha256", "ab"]), 12);
  // The byte limit applies to the sum of all text/byte arguments.
  const half = new Uint8Array(MODULES.hash.maxBytes - 1);
  assert.throws(() => validateArgs("hash", "verify", [half, "sha256", "ab"]), /byte limit/);
  assert.throws(() => validateArgs("hash", "digestMany", [new Uint8Array(), ["sha256", "sha512", "blake3", "sha256"]]), /more than 3/);
  assert.throws(() => validateArgs("text", "analyze", ["a", Infinity]), /integer/);
  assert.throws(() => validateArgs("nope", "x", []), /Unknown module/);
});
test("structured guest errors keep code and offset through worker and SDK", async () => {
  // What the worker sends for a Jco ComponentError with a toolkit-error payload.
  const componentError = Object.assign(new Error("[object Object] (see error.payload)"), {
    payload: { code: "invalid-input", message: "bad hex", offset: 3 },
  });
  const wire = serializeError(componentError);
  assert.deepEqual(wire, { kind: "guest", message: "bad hex", code: "invalid-input", offset: 3 });
  assert.deepEqual(serializeError(Object.assign(new Error("x"), { payload: "plain" })), { kind: "guest", message: "plain" });
  assert.equal(serializeError(new WebAssembly.RuntimeError("unreachable")).kind, "trap");

  const { toolkit, workers } = harness();
  const p = toolkit.run("hash", "verify", [new Uint8Array(1), "sha256", "zz"]);
  workers[0].emit({ id: workers[0].messages[0].data.id, ok: false, error: wire });
  await assert.rejects(p, e => e instanceof ToolkitError && e.kind === "guest" && e.code === "invalid-input"
    && e.offset === 3 && e.message === "bad hex" && e.module === "hash" && e.operation === "verify");
  const t = harness({ timeoutMs: 10 });
  await assert.rejects(t.toolkit.run("hash", "digest", [new Uint8Array(1), "sha256"]), e => e.kind === "timeout");
  const c = toolkit.run("hash", "digest", [new Uint8Array(1), "sha256"]);
  toolkit.cancel("hash");
  await assert.rejects(c, e => e.kind === "cancelled");
  toolkit.dispose();
});
test("versions agree: catalog, WIT package, Cargo package and CLI", () => {
  assert.deepEqual(checkVersions(fileURLToPath(new URL("../", import.meta.url))), []);
});
test("utf8Index/utf8Slicer map UTF-8 byte offsets to JS string indexes", async () => {
  const { utf8Index, utf8Slicer } = await import("../apps/shared/text.js");
  const s = "aé€😀b\ud800c"; // 1, 2, 3, 4 bytes; lone surrogate counts as U+FFFD (3)
  const toIndex = utf8Index(s);
  assert.deepEqual([0, 1, 3, 6, 10, 11, 14, 15].map(toIndex), [0, 1, 2, 3, 5, 6, 7, 8]);
  assert.equal(toIndex(3), 2); // going back restarts the cursor
  assert.throws(() => utf8Index(s)(2), /boundary/);
  const slice = utf8Slicer(s);
  assert.equal(slice(6, 10), "😀");
  assert.equal(slice(10, 15), "b\ud800c");
  assert.equal(new TextEncoder().encode(s).length, 15);
});
