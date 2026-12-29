// End-to-end tests against the native Wasmtime host (not native Rust functions).
import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, existsSync, writeFileSync, readFileSync } from "node:fs";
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
const ABC_SHA256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const ABC_BLAKE3 = "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85";
function cli(args, input) {
  return spawnSync(binary, ["--components", components, ...args], { input, encoding: "utf8" });
}
test("hash digest: stdin, several algorithms in one pass, text format", () => {
  const r = cli(["hash", "digest", "-", "-a", "sha256", "-a", "blake3"], "abc");
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(JSON.parse(r.stdout), { bytes: 3, digests: [{ algorithm: "sha256", hex: ABC_SHA256 }, { algorithm: "blake3", hex: ABC_BLAKE3 }] });
  const t = cli(["hash", "digest", "-", "--format", "text"], "abc");
  assert.equal(t.stdout, ABC_SHA256 + "  -\n");
  // Parity with the inspect component on a real file.
  const inspected = JSON.parse(run("inspect", "file", fixture)).sha256;
  assert.equal(JSON.parse(run("hash", "digest", fixture)).digests[0].hex, inspected);
});
test("hash verify and the exit-code policy", () => {
  const ok = cli(["hash", "verify", "-", "-a", "sha256", "--expected", ABC_SHA256.toUpperCase()], "abc");
  assert.equal(ok.status, 0, ok.stderr);
  assert.equal(JSON.parse(ok.stdout).matches, true);
  // 1: valid question, negative answer (result still printed).
  const mismatch = cli(["hash", "verify", "-", "-a", "sha256", "--expected", ABC_SHA256], "abd");
  assert.equal(mismatch.status, 1);
  assert.equal(JSON.parse(mismatch.stdout).matches, false);
  // 2: usage error from clap.
  assert.equal(cli(["hash", "digest", "-", "-a", "md5"], "abc").status, 2);
  // 3: file I/O.
  assert.equal(cli(["hash", "digest", join(root, "examples", "missing.bin")]).status, 3);
  // 4: rejected by the guest (structured error with code and offset)...
  const bad = cli(["hash", "verify", "-", "-a", "sha256", "--expected", "0x" + ABC_SHA256.slice(2)], "abc");
  assert.equal(bad.status, 4);
  assert.match(bad.stderr, /^toolkit: invalid-input: .*hexadecimal.* \(at 1\)\n$/);
  assert.equal(bad.stdout, "");
  // ...and by host-side checks (string-error module, invalid UTF-8).
  const top = cli(["text", "analyze", "-", "--top", "101"], "a");
  assert.equal(top.status, 4);
  assert.equal(top.stderr, "toolkit: invalid-input: top must be between 0 and 100\n");
  const notImage = cli(["image", "info", "-"], "plain text");
  assert.equal(notImage.status, 4);
  assert.match(notImage.stderr, /^toolkit: unsupported-format: /);
  assert.equal(spawnSync(binary, ["--components", components, "text", "analyze", "-"], { input: Buffer.from([0xff]) }).status, 4);
  // 5: component missing.
  const missing = spawnSync(binary, ["--components", join(root, "examples"), "hash", "digest", "-"], { input: "a", encoding: "utf8" });
  assert.equal(missing.status, 5);
  assert.match(missing.stderr, /pnpm run build hash/);
});
test("diff: compare JSON and exit status, unified output applies with patch(1)", () => {
  const dir = mkdtempSync(join(tmpdir(), "toolkit-diff-"));
  try {
    const a = join(dir, "before.txt"), b = join(dir, "after.txt");
    const old = "alpha\nbeta\ngamma\n" + Array.from({ length: 20 }, (_, i) => "line " + i + "\n").join("") + "end";
    const neu = "alpha\nBETA\ngamma\n" + Array.from({ length: 20 }, (_, i) => "line " + (i === 15 ? "fifteen" : i) + "\n").join("") + "end\n";
    writeFileSync(a, old);
    writeFileSync(b, neu);
    const same = cli(["diff", "compare", a, a]);
    assert.equal(same.status, 0, same.stderr);
    assert.equal(JSON.parse(same.stdout).identical, true);
    const r = cli(["diff", "compare", a, b]);
    assert.equal(r.status, 1, r.stderr);
    const j = JSON.parse(r.stdout);
    assert.deepEqual(j.stats, { equal: 21, inserted: 3, deleted: 3 });
    const del = j.runs.find(x => x.kind === "delete");
    assert.equal(Buffer.from(old).subarray(del.oldStart, del.oldEnd).toString(), "beta\n");

    const u = cli(["diff", "unified", a, b, "--old-label", "before.txt", "--new-label", "after.txt"]);
    assert.equal(u.status, 1, u.stderr);
    assert.match(u.stdout, /^--- before\.txt\n\+\+\+ after\.txt\n@@ -1,5 \+1,5 @@\n alpha\n-beta\n\+BETA\n/);
    assert.match(u.stdout, /-end\n\\ No newline at end of file\n\+end\n$/);
    const patchFile = join(dir, "change.patch");
    writeFileSync(patchFile, u.stdout);
    const patched = spawnSync("patch", ["-s", "-o", join(dir, "patched.txt"), a, patchFile], { encoding: "utf8" });
    if (patched.error?.code === "ENOENT") return; // patch(1) not installed
    assert.equal(patched.status, 0, patched.stderr + patched.stdout);
    assert.equal(readFileSync(join(dir, "patched.txt"), "utf8"), neu);

    // Labels cannot inject lines; both inputs from stdin is refused.
    const evil = cli(["diff", "unified", a, b, "--old-label", "x\n+++ y"]);
    assert.equal(evil.status, 4);
    assert.match(evil.stderr, /invalid-input/);
    assert.equal(cli(["diff", "compare", "-", "-"], "a").status, 4);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
test("encoding: transcode, BOM output, strict/replace policies, bom and list", () => {
  const dir = mkdtempSync(join(tmpdir(), "toolkit-enc-"));
  try {
    const legacy = join(dir, "legacy.txt");
    writeFileSync(legacy, Buffer.from([0x63, 0x61, 0x66, 0xe9, 0x0a])); // "café\n" in windows-1252
    const d = spawnSync(binary, ["--components", components, "encoding", "decode", legacy, "--from", "windows-1252"]);
    assert.equal(d.status, 0, d.stderr.toString());
    assert.equal(d.stdout.toString(), "café\n");
    const out = join(dir, "utf16.txt");
    const t = cli(["encoding", "transcode", legacy, "--from", "latin1", "--to", "utf-16le", "--write-bom", "-o", out]);
    assert.equal(t.status, 0, t.stderr);
    assert.deepEqual([...readFileSync(out)], [0xff, 0xfe, 0x63, 0, 0x61, 0, 0x66, 0, 0xe9, 0, 0x0a, 0]);
    // Round trip back through the BOM.
    const back = spawnSync(binary, ["--components", components, "encoding", "decode", out, "--from", "utf-8"]);
    assert.equal(back.stdout.toString(), "café\n"); // the UTF-16LE BOM overrides the label (sniff)
    // Strict decoding refuses invalid UTF-8 with the byte offset; replace warns on stderr.
    const strict = cli(["encoding", "decode", legacy, "--from", "utf-8"]);
    assert.equal(strict.status, 4);
    assert.match(strict.stderr, /malformed-data: Invalid UTF-8 byte sequence \(at 3\)/);
    const replaced = cli(["encoding", "decode", legacy, "--from", "utf-8", "--policy", "replace"]);
    assert.equal(replaced.status, 0);
    assert.equal(replaced.stdout, "caf\ufffd\n");
    assert.match(replaced.stderr, /warning: 1 malformed/);
    const unmappable = cli(["encoding", "encode", "-", "--to", "windows-1252"], "a😀");
    assert.equal(unmappable.status, 4);
    const q = cli(["encoding", "encode", "-", "--to", "windows-1252", "--unmappable", "question-mark"], "a😀");
    assert.equal(q.stdout, "a?");
    assert.deepEqual(JSON.parse(cli(["encoding", "bom", out]).stdout), { bom: "utf-16le", bomLength: 2, validUtf8: false, utf8ErrorOffset: 0, asciiOnly: false });
    assert.equal(JSON.parse(cli(["encoding", "list"]).stdout).length, 39);
    assert.equal(cli(["encoding", "decode", legacy, "--from", "klingon"]).status, 4);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
test("regex: find JSON with grep-like exit status, replace with expansion and --literal", () => {
  const input = "Grüße 2026-12-29\nfoo 2027-01-02\n";
  const f = cli(["regex", "find", "-", "-p", "(?m)^\\w+", "--max-matches", "5"], input);
  assert.equal(f.status, 0, f.stderr);
  const j = JSON.parse(f.stdout);
  assert.deepEqual(j.matches.map(m => [m.start, m.text]), [[0, "Grüße"], [19, "foo"]]);
  assert.equal(cli(["regex", "find", "-", "-p", "xyz"], input).status, 1);
  assert.equal(JSON.parse(cli(["regex", "find", "-", "-i", "-p", "GRÜSSE|grüße"], input).stdout).total, 1);
  const r = cli(["regex", "replace", "-", "-p", "(\\d{4})-(\\d{2})-(\\d{2})", "-r", "$3.$2.$1"], input);
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.stdout, "Grüße 29.12.2026\nfoo 02.01.2027\n");
  assert.match(r.stderr, /2 replacement/);
  assert.equal(cli(["regex", "replace", "-", "-p", "\\s+", "-r", "$0", "--literal"], "a  b").stdout, "a$0b");
  const bad = cli(["regex", "find", "-", "-p", "(unclosed"], input);
  assert.equal(bad.status, 4);
  assert.match(bad.stderr, /invalid-input: Invalid pattern/);
});
test("markdown: analyze JSON and safe HTML output", () => {
  const md = "# Title\n\n[ok](./a.md) [bad](javascript:x) [missing][ref]\n\n<script>x</script>\n";
  const a = cli(["markdown", "analyze", "-"], md);
  assert.equal(a.status, 0, a.stderr);
  const j = JSON.parse(a.stdout);
  assert.deepEqual(j.headings, [{ level: 1, text: "Title", line: 1 }]);
  assert.deepEqual(j.undefinedReferences.map(u => u.label), ["ref"]);
  assert.equal(j.rawHtml, 1);
  const h = cli(["markdown", "html", "-"], md);
  assert.equal(h.status, 0, h.stderr);
  assert.equal(h.stdout, '<h1>Title</h1>\n<p><a href="./a.md">ok</a> <a href="#">bad</a> [missing][ref]</p>\n&lt;script&gt;x&lt;/script&gt;\n');
  assert.match(h.stderr, /1 raw HTML piece\(s\) escaped, 1 unsafe URL\(s\) blocked/);
  assert.equal(cli(["markdown", "html", "-", "--raw-html", "drop"], "<i>x</i>\n").stdout, "<p>x</p>\n");
  assert.equal(cli(["markdown", "html", "-"], Buffer.from([0x23, 0xff])).status, 4); // input is not UTF-8
});
test("markdown: toc as Markdown list and JSON", () => {
  const md = "# Guide\n\n## Install\n\n### Docker\n\n## Install\n";
  const t = cli(["markdown", "toc", "-"], md);
  assert.equal(t.status, 0, t.stderr);
  assert.equal(t.stdout, "- [Guide](#guide)\n  - [Install](#install)\n    - [Docker](#docker)\n  - [Install](#install-1)\n");
  const j = cli(["markdown", "toc", "-", "--min-level", "2", "--max-level", "2", "--json"], md);
  assert.equal(j.status, 0, j.stderr);
  assert.deepEqual(JSON.parse(j.stdout), { entries: [
    { level: 2, text: "Install", anchor: "install", line: 3, depth: 0, parent: null },
    { level: 2, text: "Install", anchor: "install-1", line: 7, depth: 0, parent: null },
  ], truncated: false });
  assert.equal(cli(["markdown", "toc", "-", "--max-level", "7"], md).status, 2);
  const bad = cli(["markdown", "toc", "-", "--min-level", "3", "--max-level", "2"], md);
  assert.equal(bad.status, 4);
  assert.match(bad.stderr, /^toolkit: invalid-input: /);
});
test("base64: encode options, binary round trip through stdout, data URLs, strict decode errors", () => {
  const all = Buffer.from(Array.from({ length: 256 }, (_, i) => i));
  const e = spawnSync(binary, ["--components", components, "base64", "encode", "-"], { input: all, encoding: "utf8" });
  assert.equal(e.status, 0, e.stderr);
  assert.equal(e.stdout, all.toString("base64"));
  const url = spawnSync(binary, ["--components", components, "base64", "encode", "-", "--url-safe", "--no-padding"], { input: Buffer.from([0xfb, 0xff]), encoding: "utf8" });
  assert.equal(url.stdout, "-_8");
  const wrapped = cli(["base64", "encode", fixture, "--wrap", "64"]);
  assert.equal(wrapped.status, 0, wrapped.stderr);
  assert.ok(wrapped.stdout.includes("\n"));
  assert.ok(wrapped.stdout.split("\n").every(line => line.length <= 64));
  // Decoding writes raw bytes: stdout must carry exactly the original file.
  const d = spawnSync(binary, ["--components", components, "base64", "decode", "-"], { input: wrapped.stdout });
  assert.equal(d.status, 0, d.stderr.toString());
  assert.ok(d.stdout.equals(readFileSync(fixture)));

  const dataUrl = cli(["base64", "data-url", fixture, "--media-type", "image/png"]);
  assert.equal(dataUrl.status, 0, dataUrl.stderr);
  assert.equal(dataUrl.stdout, "data:image/png;base64," + readFileSync(fixture).toString("base64"));
  assert.deepEqual(JSON.parse(cli(["base64", "parse-data-url", "-", "--json"], dataUrl.stdout).stdout),
    { mediaType: "image/png", base64: true, bytes: readFileSync(fixture).length });
  const p = spawnSync(binary, ["--components", components, "base64", "parse-data-url", "-"], { input: dataUrl.stdout });
  assert.ok(p.stdout.equals(readFileSync(fixture)));

  const bad = cli(["base64", "decode", "-", "--strict-whitespace"], "Zm9v\n");
  assert.equal(bad.status, 4);
  assert.match(bad.stderr, /^toolkit: malformed-data: .*\(at 4\)/);
  assert.equal(cli(["base64", "decode", "-", "--padding", "required"], "Zm8").status, 4);
  assert.equal(cli(["base64", "data-url", "-", "--media-type", "not a type"], "x").status, 4);
  assert.equal(cli(["base64", "encode", "-", "--wrap", "2"], "x").status, 4);
  assert.equal(cli(["base64", "decode", "-", "--alphabet", "base32"], "x").status, 2);
});
test("csv: inspect, preview, to-json, convert to TSV, formula-safe, errors and exit codes", () => {
  const sample = join(root, "examples", "sample.csv");
  const info = JSON.parse(run("csv", "inspect", sample));
  assert.deepEqual([info.rows, info.columns, info.formulaCells], [4, 4, 1]);
  assert.deepEqual(info.headers, ["id", "name", "city", "note"]);
  const page = JSON.parse(run("csv", "preview", sample, "--start", "3", "--rows", "1"));
  assert.deepEqual(page.rows, [{ index: 3, line: 6, fields: ["4", "Katherine Johnson", "Hampton", "=1+1"] }]);
  assert.equal(JSON.parse(run("csv", "to-json", sample, "--pretty"))[2].note, "Two\nlines");
  assert.equal(cli(["csv", "to-json", "-", "--no-header", "-d", "semicolon"], "a;b\n1;2\n").stdout, '[["a","b"],["1","2"]]');
  const tsv = cli(["csv", "convert", sample, "--to-delimiter", "tab", "--formula-safe"]);
  assert.equal(tsv.status, 0, tsv.stderr);
  assert.equal(tsv.stdout.split("\n").at(-2), "4\tKatherine Johnson\tHampton\t'=1+1");
  // Write to a new file; never overwrite.
  const dir = mkdtempSync(join(tmpdir(), "toolkit-csv-"));
  try {
    const out = join(dir, "rows.json");
    assert.equal(cli(["csv", "to-json", sample, "-o", out]).status, 0);
    assert.equal(JSON.parse(readFileSync(out, "utf8")).length, 4);
    assert.equal(cli(["csv", "to-json", sample, "-o", out]).status, 3);
  } finally { rmSync(dir, { recursive: true, force: true }); }

  const ragged = cli(["csv", "to-json", "-"], "a,b\n1\n");
  assert.equal(ragged.status, 4);
  assert.match(ragged.stderr, /^toolkit: malformed-data: Record 2 \(line 2\).*\(at 4\)/);
  assert.equal(cli(["csv", "to-json", "-", "--flexible"], "a,b\n1\n").stdout, '[{"a":"1","b":null}]');
  assert.equal(cli(["csv", "to-json", "-"], "a,a\n1,2\n").status, 4);
  assert.equal(cli(["csv", "to-json", "-", "--rename-headers"], "a,a\n1,2\n").stdout, '[{"a":"1","a_2":"2"}]');
  assert.equal(cli(["csv", "preview", "-", "--rows", "501"], "a").status, 4);
  assert.equal(cli(["csv", "inspect", "-", "-d", "ab"], "a").status, 2);
});
test("qr: info, svg, png, terminal, text sources, errors and exit codes", () => {
  const info = JSON.parse(run("qr", "info", "--text", "HELLO WORLD", "--ec", "quartile"));
  assert.deepEqual(info, { version: 1, ecLevel: "quartile", size: 21, segments: [{ mode: "alphanumeric", bytes: 11 }], dataBits: 74, capacityBits: 104 });
  // A file or stdin loses one trailing line break; --text is used as given.
  assert.equal(JSON.parse(cli(["qr", "info", "-"], "Grüße\r\n").stdout).segments[0].bytes, 7);
  assert.equal(JSON.parse(run("qr", "info", "--text", "Grüße\n")).segments[0].bytes, 8);
  const svg = cli(["qr", "svg", "-t", "hi", "--scale", "2", "--quiet-zone", "1", "--dark", "#036", "--light", "transparent"]);
  assert.equal(svg.status, 0, svg.stderr);
  assert.match(svg.stdout, /^<svg [^>]*width="46" height="46" viewBox="0 0 23 23"/);
  assert.match(svg.stdout, /<path fill="#003366" d="M1,1h7v1h-7z/);
  assert.ok(!svg.stdout.includes("<rect"));
  const term = run("qr", "terminal", "-t", "hi").split("\n");
  assert.equal(term.length, 14); // (21 + 2×2) / 2 rounded up, plus the final newline
  assert.equal([...term[0]].length, 25);
  const dir = mkdtempSync(join(tmpdir(), "toolkit-qr-"));
  try {
    const out = join(dir, "code.png");
    assert.equal(cli(["qr", "png", "-t", "https://example.com/", "-o", out]).status, 0);
    const png = readFileSync(out);
    assert.equal(png.subarray(1, 4).toString("latin1"), "PNG");
    assert.equal(png.readUInt32BE(16), 33 * 8); // version 2 (25 modules) + 2×4 margin
    assert.equal(cli(["qr", "png", "-t", "x", "-o", out]).status, 3);
  } finally { rmSync(dir, { recursive: true, force: true }); }

  const long = cli(["qr", "info", "-t", "a".repeat(3000)]);
  assert.equal(long.status, 4);
  assert.match(long.stderr, /^toolkit: limit-exceeded: The text \(3000 bytes\) does not fit/);
  assert.equal(cli(["qr", "png", "-t", "x", "--min-version", "40", "--scale", "64", "-o", "-"]).status, 4);
  assert.equal(cli(["qr", "svg", "-t", "x", "--dark", "red"]).status, 2);
  assert.equal(cli(["qr", "svg", "-t", "x", "--dark", "#fff", "--light", "#fff"]).status, 4);
  assert.equal(cli(["qr", "info"]).status, 2);
});
test("pdf: page count, split into a directory without overwriting, range errors", () => {
  const sample = join(root, "examples", "sample.pdf");
  assert.equal(run("pdf", "page-count", sample), "3\n");
  const dir = mkdtempSync(join(tmpdir(), "toolkit-pdf-"));
  try {
    const r = cli(["pdf", "split", sample, "--pages", "1-2,3", "-d", dir]);
    assert.equal(r.status, 0, r.stderr);
    assert.deepEqual(r.stdout.trim().split("\n"), [join(dir, "sample-1-2.pdf"), join(dir, "sample-3.pdf")]);
    const first = readFileSync(join(dir, "sample-1-2.pdf"), "latin1");
    assert.ok(first.startsWith("%PDF-") && first.includes("(Page 1)") && first.includes("(Page 2)") && !first.includes("(Page 3)"));
    assert.equal(run("pdf", "page-count", join(dir, "sample-3.pdf")), "1\n");
    // stdin, --every and --prefix.
    const e = spawnSync(binary, ["--components", components, "pdf", "split", "-", "--every", "2", "-d", dir, "--prefix", "x"], { input: readFileSync(sample), encoding: "utf8" });
    assert.equal(e.status, 0, e.stderr);
    assert.deepEqual(e.stdout.trim().split("\n"), [join(dir, "x-1-2.pdf"), join(dir, "x-3.pdf")]);
    // Nothing is written when any destination exists.
    const again = cli(["pdf", "split", sample, "-d", dir, "--prefix", "all"]);
    assert.ok(existsSync(join(dir, "all-3.pdf")));
    assert.equal(again.status, 0, again.stderr);
    const clash = cli(["pdf", "split", sample, "--pages", "3,1-2", "-d", dir]);
    assert.equal(clash.status, 3);
    assert.match(clash.stderr, /will not overwrite/);
    assert.equal(cli(["pdf", "split", sample, "--pages", "1,1", "-d", dir, "--prefix", "dup"]).status, 4);
    assert.ok(!existsSync(join(dir, "dup-1.pdf")));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  const bad = cli(["pdf", "split", sample, "--pages", "1,9"]);
  assert.equal(bad.status, 4);
  assert.equal(bad.stderr, "toolkit: invalid-input: Page 9 does not exist; the document has 3 pages (at 2)\n");
  assert.equal(cli(["pdf", "page-count", "-"], "not a pdf").status, 4);
  assert.equal(cli(["pdf", "split", sample, "--pages", "1", "--every", "2"]).status, 2);
});
test("pdf: encrypt with OS randomness, environment passwords, permissions; never overwriting", () => {
  const sample = join(root, "examples", "sample.pdf");
  const dir = mkdtempSync(join(tmpdir(), "toolkit-pdf-encrypt-"));
  try {
    const out = join(dir, "protected.pdf");
    const r = cli(["pdf", "encrypt", sample, "-o", out, "--user-password", "user", "--owner-password", "owner", "--deny", "copy,modify"]);
    assert.equal(r.status, 0, r.stderr);
    const pdf = readFileSync(out, "latin1");
    assert.ok(pdf.startsWith("%PDF-1.7") && pdf.includes("/V 5") && !pdf.includes("(Page "));
    const p = Number(/\/P (-?\d+)/.exec(pdf)[1]);
    assert.ok((p & 4) && !(p & 8) && !(p & 16));
    // The module refuses its own encrypted output; the file exists and is not overwritten.
    assert.equal(cli(["pdf", "page-count", out]).status, 4);
    assert.equal(cli(["pdf", "encrypt", sample, "-o", out, "--user-password", "x"]).status, 3);
    // Two runs differ (fresh randomness each time).
    const again = join(dir, "again.pdf");
    assert.equal(cli(["pdf", "encrypt", sample, "-o", again, "--user-password", "user", "--owner-password", "owner", "--deny", "copy,modify"]).status, 0);
    assert.notEqual(readFileSync(again, "latin1"), pdf);
    // Passwords from the environment, AES-128, stdin to stdout.
    const s = spawnSync(binary, ["--components", components, "pdf", "encrypt", "-", "-o", "-", "--cipher", "aes128"],
      { input: readFileSync(sample), env: { ...process.env, TOOLKIT_PDF_USER_PASSWORD: "env-secret" } });
    assert.equal(s.status, 0, String(s.stderr));
    const text = s.stdout.toString("latin1");
    assert.ok(text.startsWith("%PDF-1.6") && text.includes("/AESV2"));
    // No password at all, and a bad permission name, are usage errors.
    const none = cli(["pdf", "encrypt", sample, "-o", join(dir, "none.pdf")]);
    assert.equal(none.status, 4);
    assert.match(none.stderr, /password/);
    assert.equal(cli(["pdf", "encrypt", sample, "-o", join(dir, "x.pdf"), "--user-password", "u", "--deny", "nope"]).status, 2);
    const latin = cli(["pdf", "encrypt", sample, "-o", join(dir, "x.pdf"), "--user-password", "✓", "--cipher", "aes128"]);
    assert.equal(latin.status, 4);
    assert.match(latin.stderr, /Latin-1/);
    assert.ok(!existsSync(join(dir, "x.pdf")) && !existsSync(join(dir, "none.pdf")));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("pdf: decrypt with either password or the environment, reports the protection; never overwriting", () => {
  const sample = join(root, "examples", "sample.pdf");
  const dir = mkdtempSync(join(tmpdir(), "toolkit-pdf-decrypt-"));
  try {
    const locked = join(dir, "locked.pdf");
    assert.equal(cli(["pdf", "encrypt", sample, "-o", locked, "--user-password", "user", "--owner-password", "owner", "--deny", "copy,modify"]).status, 0);
    const out = join(dir, "plain.pdf");
    const r = cli(["pdf", "decrypt", locked, "-o", out, "--password", "user"]);
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stderr, /AES-256, opened with the user password; restrictions removed: modify, copy/);
    const plain = readFileSync(out, "latin1");
    assert.ok(plain.startsWith("%PDF-") && !plain.includes("/Encrypt"));
    assert.equal(cli(["pdf", "page-count", out]).stdout.trim(), cli(["pdf", "page-count", sample]).stdout.trim());
    // Existing output: exit 3 before anything is read.
    assert.equal(cli(["pdf", "decrypt", locked, "-o", out, "--password", "user"]).status, 3);
    // Owner password from the environment, stdin to stdout.
    const s = spawnSync(binary, ["--components", components, "pdf", "decrypt", "-", "-o", "-"],
      { input: readFileSync(locked), env: { ...process.env, TOOLKIT_PDF_PASSWORD: "owner" } });
    assert.equal(s.status, 0, String(s.stderr));
    assert.match(String(s.stderr), /owner password/);
    assert.ok(!s.stdout.toString("latin1").includes("/Encrypt"));
    // Wrong, missing password and unencrypted input are input errors; nothing is written.
    const wrong = cli(["pdf", "decrypt", locked, "-o", join(dir, "x.pdf"), "--password", "nope"]);
    assert.equal(wrong.status, 4);
    assert.match(wrong.stderr, /password is incorrect/);
    const none = cli(["pdf", "decrypt", locked, "-o", join(dir, "x.pdf")]);
    assert.equal(none.status, 4);
    assert.match(none.stderr, /needs a password/);
    assert.match(cli(["pdf", "decrypt", sample, "-o", join(dir, "x.pdf")]).stderr, /not encrypted/);
    assert.ok(!existsSync(join(dir, "x.pdf")));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("pdf: merge files and stdin with page selections, never overwriting", () => {
  const sample = join(root, "examples", "sample.pdf");
  const dir = mkdtempSync(join(tmpdir(), "toolkit-pdf-merge-"));
  try {
    const out = join(dir, "merged.pdf");
    const r = cli(["pdf", "merge", sample, sample, "--pages", "2=3,1", "-o", out]);
    assert.equal(r.status, 0, r.stderr);
    assert.equal(run("pdf", "page-count", out), "5\n");
    const parts = cli(["pdf", "split", out, "-d", dir]);
    assert.equal(parts.status, 0, parts.stderr);
    const label = n => readFileSync(join(dir, "merged-" + n + ".pdf"), "latin1").match(/\(Page (\d+)\)/)[1];
    assert.deepEqual([1, 2, 3, 4, 5].map(label), ["1", "2", "3", "3", "1"]);
    // An existing output is refused before anything is read.
    const again = cli(["pdf", "merge", sample, "-o", out]);
    assert.equal(again.status, 3);
    assert.match(again.stderr, /will not overwrite/);
    // stdin as one of the inputs, and stdout as the output.
    const s = spawnSync(binary, ["--components", components, "pdf", "merge", "-", sample, "-p", "1=2", "-o", "-"], { input: readFileSync(sample) });
    assert.equal(s.status, 0, String(s.stderr));
    const stdoutPdf = join(dir, "stdout.pdf");
    writeFileSync(stdoutPdf, s.stdout);
    assert.equal(run("pdf", "page-count", stdoutPdf), "4\n");
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  const bad = cli(["pdf", "merge", sample, sample, "-p", "2=1,9", "-o", "-"]);
  assert.equal(bad.status, 4);
  assert.equal(bad.stderr, "toolkit: invalid-input: File 2: Page 9 does not exist; the document has 3 pages (at 2)\n");
  assert.equal(cli(["pdf", "merge", sample, "-p", "3=1", "-o", "-"]).status, 4);
  assert.equal(cli(["pdf", "merge", sample, "-p", "1=1", "-p", "1=2", "-o", "-"]).status, 4);
  assert.equal(cli(["pdf", "merge", "-", "-", "-o", "-"], "x").status, 4);
  assert.equal(cli(["pdf", "merge", sample]).status, 2);
});
