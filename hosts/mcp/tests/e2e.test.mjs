// End-to-end proof of concept: installs the staged npm tarballs (dist/npm, from
// scripts/stage-mcp.mjs) into a fresh directory outside the checkout, spawns the installed
// `geenii-toolkit-mcp` bin over stdio and drives it with the official MCP v2 client.
// No mocks: every tool call runs the real Jco-generated WebAssembly in a worker thread.
import test, { after, before } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, readdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { Client } from "@modelcontextprotocol/client";
import { StdioClientTransport } from "@modelcontextprotocol/client/stdio";

const repo = fileURLToPath(new URL("../../../", import.meta.url));
const npmDir = join(repo, "dist/npm");
const work = mkdtempSync(join(tmpdir(), "toolkit-mcp-e2e-"));
const install = join(work, "install");
const files = join(work, "files");
const outside = join(work, "outside");
let bin;

before(() => {
  const tarballs = readdirSync(npmDir).filter(f => f.endsWith(".tgz")).map(f => join(npmDir, f));
  assert.ok(tarballs.length >= 4, "run node scripts/stage-mcp.mjs first");
  mkdirSync(install);
  writeFileSync(join(install, "package.json"), '{"name":"e2e","private":true}');
  execFileSync("npm", ["install", "--no-audit", "--no-fund", "--loglevel=error", ...tarballs], { cwd: install, stdio: "inherit" });
  bin = join(install, "node_modules/.bin/geenii-toolkit-mcp");

  mkdirSync(join(files, "sub"), { recursive: true });
  mkdirSync(outside);
  writeFileSync(join(files, "abc.txt"), "abc");
  writeFileSync(join(files, "blob.xyz"), Buffer.from([0, 255]));
  writeFileSync(join(files, "sub/hello.txt"), "hello\n");
  writeFileSync(join(outside, "secret.txt"), "secret");
  writeFileSync(join(work, "files-sibling.txt"), "sibling"); // sibling-prefix bait: ".../files-sibling.txt"
  symlinkSync(join(outside, "secret.txt"), join(files, "escape.txt"));
  symlinkSync(join(files, "abc.txt"), join(files, "inside-link.txt"));
  writeFileSync(join(files, "too-big.bin"), Buffer.alloc(64 * 1024 * 1024 + 1));
  writeFileSync(join(files, "large.bin"), Buffer.alloc(48 * 1024 * 1024, 7));
  if (process.platform !== "win32") execFileSync("mkfifo", [join(files, "fifo")]);
});
after(() => rmSync(work, { recursive: true, force: true }));

/** Spawns the installed server; stderr is captured so tests can see which modules loaded. */
async function connect(args, clientOptions = {}) {
  const transport = new StdioClientTransport({ command: bin, args: ["--log-level", "debug", ...args], cwd: work, stderr: "pipe" });
  let stderr = "";
  transport.stderr?.on("data", chunk => { stderr += chunk; });
  const client = new Client({ name: "toolkit-e2e", version: "0.0.0" }, clientOptions);
  await client.connect(transport);
  return { client, transport, stderr: () => stderr };
}
const workerStarts = (stderr, module) => stderr.split("\n").filter(l => l.includes(`starting worker for ${module}@`)).length;
const errorText = result => (assert.equal(result.isError, true, JSON.stringify(result)), result.content[0].text);
const call = (client, name, args, options) => client.callTool({ name, arguments: args }, options);

test("--help, --version and invalid flags exit before serving", () => {
  assert.match(execFileSync(bin, ["--version"], { encoding: "utf8" }), /^0\.1\.0\n$/);
  assert.match(execFileSync(bin, ["--help"], { encoding: "utf8" }), /--modules <list>/);
  for (const args of [["--modules", "text,nope"], ["--timeout-ms", "0"], ["--root", join(work, "missing")], ["--what"]]) {
    const r = spawnSync(bin, args, { encoding: "utf8" });
    assert.equal(r.status, 2, args.join(" "));
    assert.equal(r.stdout, "", "nothing on stdout");
    assert.match(r.stderr, /^geenii-toolkit-mcp: /);
  }
});

test("stdout carries only JSON-RPC (raw 2025 handshake, list, call)", () => {
  const lines = [
    { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "raw", version: "0" } } },
    { jsonrpc: "2.0", method: "notifications/initialized" },
    { jsonrpc: "2.0", id: 2, method: "tools/list" },
    { jsonrpc: "2.0", id: 3, method: "tools/call", params: { name: "text_analyze", arguments: { text: "a b a" } } },
  ].map(m => JSON.stringify(m)).join("\n") + "\n";
  // The server aborts requests still in flight when stdin ends, so keep stdin open briefly.
  const server = spawnSync("sh", ["-c", `(cat; sleep 2) | "${bin}" --log-level debug`], { input: lines, encoding: "utf8", timeout: 20_000 });
  const out = server.stdout.trim().split("\n");
  const messages = out.map(l => JSON.parse(l)); // throws on any non-JSON line
  assert.deepEqual(messages.map(m => m.id), [1, 2, 3]);
  assert.equal(messages[2].result.structuredContent.words, 3);
  assert.match(server.stderr, /starting worker for text@0\.2\.0/); // diagnostics only on stderr
});

test("legacy-era client: tools, lazy loading, real results, errors, recovery", async () => {
  const { client, stderr } = await connect(["--root", files]);
  try {
    assert.equal(client.getServerVersion().name, "geenii-toolkit");
    const { tools } = await client.listTools();
    assert.deepEqual(tools.map(t => t.name).sort(), [
      "base64_decode", "base64_encode", "data_url_decode", "data_url_encode",
      "file_base64_encode", "file_data_url", "file_hash", "markdown_toc", "text_analyze",
    ]);
    for (const t of tools) {
      assert.equal(t.annotations.readOnlyHint, true);
      assert.equal(t.inputSchema.type, "object");
      assert.ok(t.outputSchema, t.name + " has an output schema");
    }
    assert.equal(workerStarts(stderr(), ""), 0, "tools/list loads no WebAssembly");

    // text_analyze: identical to calling the Jco module directly (tests/components.test.mjs).
    const input = "Café cafe\u0301 Rust rust\n👩‍💻";
    const r = await call(client, "text_analyze", { text: input });
    assert.ok(!r.isError, JSON.stringify(r));
    const direct = (await import(new URL("dist/web/modules/text/0.2.0/text.js", "file://" + repo).href)).api.analyze(input, 10);
    assert.deepEqual(r.structuredContent, direct);
    assert.deepEqual(JSON.parse(r.content[0].text), direct);
    assert.equal(r.structuredContent.words, 4);
    assert.deepEqual(r.structuredContent.topWords[0], { word: "café", count: 2 });
    assert.equal(workerStarts(stderr(), "text"), 1);
    assert.equal(workerStarts(stderr(), "markdown") + workerStarts(stderr(), "hash") + workerStarts(stderr(), "base64"), 0, "only the called module loaded");

    // markdown_toc: tree, anchors and null parents.
    const toc = await call(client, "markdown_toc", { markdown: "# Guide\n\n## Install\n\n## Install\n\n```\n# no\n```\n", maxLevel: 3 });
    assert.ok(!toc.isError, JSON.stringify(toc));
    assert.deepEqual(toc.structuredContent.entries.map(e => [e.anchor, e.depth, e.parent]), [["guide", 0, null], ["install", 1, 0], ["install-1", 1, 0]]);
    assert.equal(toc.content[0].text, "- [Guide](#guide)\n  - [Install](#install)\n  - [Install](#install-1)\n");
    // Guest toolkit-error passes through with its code.
    assert.match(errorText(await call(client, "markdown_toc", { markdown: "# a", minLevel: 3, maxLevel: 2 })), /^invalid-input: Heading levels/);
    // Host limit before the guest is called.
    assert.match(errorText(await call(client, "text_analyze", { text: "é".repeat(2 * 1024 * 1024 + 1) })), /^limit-exceeded: /);
    // Schema validation (top > 100) is a tool error from the SDK; no module is called.
    assert.match(errorText(await call(client, "text_analyze", { text: "x", top: 101 })), /^Input validation error: .*top: Too big/);

    // file_hash: reads under --root only.
    const h = await call(client, "file_hash", { path: "abc.txt", algorithms: ["sha256", "blake3"] });
    assert.ok(!h.isError, JSON.stringify(h));
    assert.deepEqual(h.structuredContent, { path: "abc.txt", bytes: 3, digests: [
      { algorithm: "sha256", hex: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" },
      { algorithm: "blake3", hex: "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85" },
    ] });
    assert.equal((await call(client, "file_hash", { path: join(files, "sub/hello.txt") })).structuredContent.bytes, 6);
    assert.equal((await call(client, "file_hash", { path: "inside-link.txt" })).structuredContent.bytes, 3);
    for (const path of ["../outside/secret.txt", join(outside, "secret.txt"), "escape.txt", "../files-sibling.txt", "/etc/hosts", "../outside/missing.txt"]) {
      const text = errorText(await call(client, "file_hash", { path }));
      assert.match(text, /^permission-denied: /, path);
      assert.ok(!text.includes(work), "no host path in: " + text);
    }
    assert.match(errorText(await call(client, "file_hash", { path: "nope.txt" })), /^file-not-found: File not found: nope\.txt$/);
    assert.match(errorText(await call(client, "file_hash", { path: "sub" })), /^invalid-input: Not a regular file/);
    assert.match(errorText(await call(client, "file_hash", { path: "too-big.bin" })), /^limit-exceeded: /);
    if (process.platform !== "win32") assert.match(errorText(await call(client, "file_hash", { path: "fifo" })), /^invalid-input: Not a regular file/);

    // The protocol stays responsive while a module computes in its worker.
    let hashDone = false;
    const big = call(client, "file_hash", { path: "large.bin", algorithms: ["sha256", "sha512", "blake3"] }).then(x => { hashDone = true; return x; });
    await new Promise(r => setTimeout(r, 20));
    await client.ping();
    await call(client, "text_analyze", { text: "still answering" });
    assert.equal(hashDone, false, "ping and another module's call returned while hashing 48 MiB");
    const bigResult = await big;
    assert.ok(!bigResult.isError, JSON.stringify(bigResult));
    assert.equal(bigResult.structuredContent.bytes, 48 * 1024 * 1024);

    // Cancellation terminates the busy worker; the next call starts a fresh one.
    const controller = new AbortController();
    const cancelled = call(client, "file_hash", { path: "large.bin", algorithms: ["sha256", "sha512", "blake3"] }, { signal: controller.signal });
    setTimeout(() => controller.abort(), 50);
    await assert.rejects(cancelled);
    const again = await call(client, "file_hash", { path: "abc.txt" });
    assert.ok(!again.isError, JSON.stringify(again));
    assert.equal(workerStarts(stderr(), "hash"), 2, "cancelled worker was replaced:\n" + stderr());
  } finally {
    await client.close();
  }
});

test("2026-07-28 client (version negotiation) sees the same tools and results", async () => {
  const { client } = await connect([], { versionNegotiation: { mode: "auto" } });
  try {
    assert.equal(client.getNegotiatedProtocolVersion(), "2026-07-28");
    const { tools } = await client.listTools();
    assert.deepEqual(tools.map(t => t.name).sort(), ["base64_decode", "base64_encode", "data_url_decode", "data_url_encode", "markdown_toc", "text_analyze"], "no file tool without --root");
    const r = await call(client, "text_analyze", { text: "one two two" });
    assert.equal(r.structuredContent.uniqueWords, 2);
  } finally {
    await client.close();
  }
});

test("--modules limits the tools; --timeout-ms stops a long call and the server recovers", async () => {
  const { client, stderr } = await connect(["--modules", "hash", "--root", files, "--timeout-ms", "20"]);
  try {
    const { tools } = await client.listTools();
    assert.deepEqual(tools.map(t => t.name), ["file_hash"]);
    assert.match(errorText(await call(client, "file_hash", { path: "large.bin", algorithms: ["sha256", "sha512", "blake3"] })), /^timeout: The operation exceeded 20 ms/);
    const ok = await call(client, "file_hash", { path: "abc.txt" });
    assert.ok(!ok.isError, JSON.stringify(ok));
    assert.equal(workerStarts(stderr(), "hash"), 2);
  } finally {
    await client.close();
  }
});

test("base64 tools: encode/decode text and hex, data URLs, files, errors", async () => {
  const { client, stderr } = await connect(["--modules", "base64", "--root", files]);
  try {
    const { tools } = await client.listTools();
    assert.deepEqual(tools.map(t => t.name).sort(), ["base64_decode", "base64_encode", "data_url_decode", "data_url_encode", "file_base64_encode", "file_data_url"]);
    assert.equal(workerStarts(stderr(), "base64"), 0, "tools/list loads no WebAssembly");
    const ok = r => (assert.ok(!r.isError, JSON.stringify(r)), r);

    // Encoding matches Node's Buffer for both alphabets, with and without padding.
    const text = "Grüße 👋 ?>?";
    const e = ok(await call(client, "base64_encode", { input: text }));
    assert.deepEqual(e.structuredContent, { base64: Buffer.from(text).toString("base64"), inputBytes: Buffer.byteLength(text) });
    assert.equal(e.content[0].text, Buffer.from(text).toString("base64"));
    const u = ok(await call(client, "base64_encode", { input: text, alphabet: "url-safe", padding: false }));
    assert.equal(u.structuredContent.base64, Buffer.from(text).toString("base64url"));
    const bin = Buffer.from(Array.from({ length: 256 }, (_, i) => i));
    const hx = ok(await call(client, "base64_encode", { input: bin.toString("hex").replace(/(..)/g, "$1 "), inputEncoding: "hex", lineLength: 76 }));
    assert.equal(hx.structuredContent.base64, bin.toString("base64").match(/.{1,76}/g).join("\n"));
    assert.equal(workerStarts(stderr(), "base64"), 1);

    // Decoding: printable UTF-8 comes back as text, binary as hex; metadata passes through.
    const d = ok(await call(client, "base64_decode", { base64: u.structuredContent.base64 }));
    assert.deepEqual(d.structuredContent, { size: Buffer.byteLength(text), encoding: "utf-8", data: text, alphabet: "url-safe", padded: false, whitespace: 0 });
    const db = ok(await call(client, "base64_decode", { base64: hx.structuredContent.base64 }));
    assert.deepEqual([db.structuredContent.encoding, db.structuredContent.data, db.structuredContent.whitespace], ["hex", bin.toString("hex"), 4]);
    assert.equal(ok(await call(client, "base64_decode", { base64: "AAEC", output: "hex" })).structuredContent.data, "000102");
    assert.equal(ok(await call(client, "base64_decode", { base64: "aGk=", output: "hex" })).structuredContent.data, "6869");

    // Guest errors keep their code and byte offset; host checks come first.
    assert.match(errorText(await call(client, "base64_decode", { base64: "Zm9v!" })), /^malformed-data: .*\(at byte 4\)$/);
    assert.match(errorText(await call(client, "base64_decode", { base64: "Zm8", padding: "required" })), /^malformed-data: /);
    assert.match(errorText(await call(client, "base64_decode", { base64: "Zm9v\n", ignoreWhitespace: false })), /^malformed-data: .*\(at byte 4\)$/);
    assert.match(errorText(await call(client, "base64_decode", { base64: "/w==", output: "utf-8" })), /^invalid-input: .*not valid UTF-8/);
    assert.match(errorText(await call(client, "base64_encode", { input: "abc", inputEncoding: "hex" })), /^invalid-input: input has an odd number/);
    assert.match(errorText(await call(client, "base64_encode", { input: "zz", inputEncoding: "hex" })), /^invalid-input: input is not hexadecimal/);
    assert.match(errorText(await call(client, "base64_encode", { input: "x".repeat(4 * 1024 * 1024 + 1) })), /^limit-exceeded: /);
    assert.match(errorText(await call(client, "base64_encode", { input: "x", lineLength: 3 })), /^Input validation error: /);

    // data: URLs, both directions.
    const du = ok(await call(client, "data_url_encode", { input: "hi there" }));
    assert.deepEqual(du.structuredContent, { dataUrl: "data:text/plain;charset=utf-8;base64,aGkgdGhlcmU=", mediaType: "text/plain;charset=utf-8", inputBytes: 8 });
    assert.equal(ok(await call(client, "data_url_encode", { input: "89504e47", inputEncoding: "hex" })).structuredContent.dataUrl, "data:application/octet-stream;base64,iVBORw==");
    assert.match(errorText(await call(client, "data_url_encode", { input: "x", mediaType: "not a type" })), /^invalid-input: /);
    const pd = ok(await call(client, "data_url_decode", { dataUrl: du.structuredContent.dataUrl }));
    assert.deepEqual(pd.structuredContent, { size: 8, encoding: "utf-8", data: "hi there", mediaType: "text/plain;charset=utf-8", base64: true });
    const pct = ok(await call(client, "data_url_decode", { dataUrl: "data:,a%20b%00" }));
    assert.deepEqual(pct.structuredContent, { size: 4, encoding: "hex", data: "61206200", mediaType: "text/plain;charset=US-ASCII", base64: false });
    assert.match(errorText(await call(client, "data_url_decode", { dataUrl: "http://example.com" })), /^[a-z-]+: /);

    // Files: under --root only, size-limited, media type from the extension.
    const f = ok(await call(client, "file_base64_encode", { path: "sub/hello.txt" }));
    assert.deepEqual(f.structuredContent, { path: "sub/hello.txt", bytes: 6, base64: "aGVsbG8K" });
    const fu = ok(await call(client, "file_data_url", { path: "abc.txt" }));
    assert.deepEqual(fu.structuredContent, { path: "abc.txt", bytes: 3, mediaType: "text/plain;charset=utf-8", dataUrl: "data:text/plain;charset=utf-8;base64,YWJj" });
    assert.equal(ok(await call(client, "file_data_url", { path: "abc.txt", mediaType: "application/x-abc" })).structuredContent.dataUrl, "data:application/x-abc;base64,YWJj");
    assert.equal(ok(await call(client, "file_data_url", { path: "blob.xyz" })).structuredContent.dataUrl, "data:application/octet-stream;base64,AP8=");
    for (const path of ["../outside/secret.txt", "escape.txt"]) assert.match(errorText(await call(client, "file_base64_encode", { path })), /^permission-denied: /, path);
    assert.match(errorText(await call(client, "file_data_url", { path: "large.bin" })), /^limit-exceeded: /);
    assert.equal(workerStarts(stderr(), "base64"), 1, "one worker served every call");
  } finally {
    await client.close();
  }
});

test("closing the client ends the server process", async () => {
  const { client, transport } = await connect([]);
  await call(client, "text_analyze", { text: "x" }); // a live worker must not keep it running
  const pid = transport.pid;
  assert.ok(pid);
  await client.close();
  for (let i = 0; i < 50; i++) {
    try { process.kill(pid, 0); } catch { return; }
    await new Promise(r => setTimeout(r, 100));
  }
  assert.fail("server still running 5 s after close");
});
