import test from "node:test";
import assert from "node:assert/strict";
import { Toolkit } from "../apps/demo/sdk.js";
import { MODULES, moduleURL, validateOperation } from "../apps/demo/catalog.js";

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
  assert.equal(moduleURL("https://cdn.example/modules/", "text").href, "https://cdn.example/modules/text/0.1.0/text.js");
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
  assert.equal(workers.length, 0);
});
