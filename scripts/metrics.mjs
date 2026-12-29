// Baseline metrics for every built module: artifact sizes, initialization time,
// representative workload duration and peak memory, in three hosts (Node/Jco,
// Chromium via Playwright, Wasmtime CLI). Writes dist/metrics.json and prints a
// Markdown summary.
//
//   pnpm run build && cargo build --release -p toolkit-cli && pnpm run metrics
//   pnpm run metrics -- --no-browser --no-cli     # Node/Jco and sizes only
//
// Numbers are machine-dependent: compare runs from the same machine only.
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, writeFileSync, mkdtempSync, rmSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { gzipSync, brotliCompressSync } from "node:zlib";
import { tmpdir, cpus, totalmem, platform, arch, release } from "node:os";
import { MODULES } from "../apps/sdk/catalog.js";

const root = fileURLToPath(new URL("../", import.meta.url));
const args = process.argv.slice(2).filter(a => a !== "--");
const WARM_RUNS = 5;
const median = xs => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
const ms = n => Math.round(n * 10) / 10;

// Representative inputs, generated deterministically (no external fixtures).
function textInput() {
  const para = "Rust makes portable tools possible. Café café naïve 世界 👩‍💻 — the quick brown fox jumps over the lazy dog.\n";
  return para.repeat(Math.ceil(1024 * 1024 / Buffer.byteLength(para))); // ≈1 MiB
}
function bytesInput() {
  const out = new Uint8Array(16 * 1024 * 1024); // 16 MiB, xorshift fill
  let x = 0x9e3779b9;
  for (let i = 0; i < out.length; i++) { x ^= x << 13; x ^= x >>> 17; x ^= x << 5; out[i] = x & 0xff; }
  return out;
}
// ≈1 MiB "new" text: every 50th line of textInput() changed.
function editedText() {
  return textInput().split("\n").map((l, i) => (i % 50 === 7 ? l.replace("quick", "slow") : l)).join("\n");
}
function markdownInput() {
  const section = "## Section\n\nSome *emphasis*, a [link](https://example.com) and `code`. Grüße 👩‍💻\n\n- [x] done\n- [ ] todo\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() {}\n```\n\n";
  return section.repeat(Math.ceil(1024 * 1024 / Buffer.byteLength(section)));
}
// ≈4 MiB CSV: header + rows with a quoted, comma-containing field.
function csvInput() {
  const rows = ["id,name,city,amount,note"];
  for (let i = 0; rows.length * 52 < 4 * 1024 * 1024; i++) rows.push(i + ",Name " + i + ",City " + (i % 97) + "," + (i * 7 % 1000) + ".5,\"note, " + i + "\"");
  return new TextEncoder().encode(rows.join("\n") + "\n");
}
// A 200-page PDF (one text line per page, shared font), built with a classic xref table.
function pdfInput() {
  const pages = 200, objects = [null, "<< /Type /Catalog /Pages 2 0 R >>", "",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"];
  const kids = [];
  for (let n = 1; n <= pages; n++) {
    const content = "BT /F1 24 Tf 72 720 Td (Page " + n + " " + "lorem ipsum ".repeat(20) + ") Tj ET";
    kids.push(objects.length + " 0 R");
    objects.push("<< /Type /Page /Parent 2 0 R /Contents " + (objects.length + 1) + " 0 R >>",
      "<< /Length " + content.length + " >>\nstream\n" + content + "\nendstream");
  }
  objects[2] = "<< /Type /Pages /Kids [" + kids.join(" ") + "] /Count " + pages + " /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> >>";
  let pdf = "%PDF-1.4\n";
  const offsets = [];
  objects.forEach((body, id) => { if (id) { offsets[id] = pdf.length; pdf += id + " 0 obj\n" + body + "\nendobj\n"; } });
  const xref = pdf.length;
  pdf += "xref\n0 " + objects.length + "\n0000000000 65535 f \n" + offsets.slice(1).map(o => String(o).padStart(10, "0") + " 00000 n \n").join("")
    + "trailer\n<< /Size " + objects.length + " /Root 1 0 R >>\nstartxref\n" + xref + "\n%%EOF\n";
  return new TextEncoder().encode(pdf);
}
const F = { caseInsensitive: false, multiLine: false, dotMatchesNewLine: false };
const WORKLOADS = {
  text: { label: "analyze ≈1 MiB text, top 10", run: (api, input) => api.analyze(input, 10), input: textInput },
  inspect: { label: "file() on 16 MiB", run: (api, input) => api.file(input), input: bytesInput },
  // 1920×1080 PNG made by the component itself from the 64×40 fixture, then PNG→JPEG q85.
  image: {
    label: "convert 1920×1080 PNG → JPEG q85",
    run: (api, input) => api.convert(input, "jpeg", 85),
    input: api => api.resize(new Uint8Array(readFileSync(join(root, "examples/sample.png"))), 1920, 1080, "png", 85),
  },
  hash: { label: "SHA-256 + BLAKE3 of 16 MiB, one pass", run: (api, input) => api.digestMany(input, ["sha256", "blake3"]), input: bytesInput },
  diff: {
    label: "line compare ≈1 MiB vs edited copy (Myers)",
    run: (api, [a, b]) => api.compare(a, b, { granularity: "line", algorithm: "myers", ignoreCr: false, maxRuns: 2000 }),
    input: () => [textInput(), editedText()],
  },
  encoding: {
    label: "decode ≈1 MiB windows-1252",
    run: (api, input) => api.decode(input, "windows-1252", { policy: "strict", bom: "sniff" }),
    input: api => api.encode(textInput(), "windows-1252", { policy: "html-reference", writeBom: false }).bytes,
  },
  regex: { label: "find (\\p{L}+) (\\p{L}+) in ≈1 MiB, 2000 listed", run: (api, input) => api.find(input, "(\\p{L}+) (\\p{L}+)", F, 2000), input: textInput },
  markdown: { label: "toHtml ≈1 MiB Markdown (GFM)", run: (api, input) => api.toHtml(input, { rawHtml: "escape", gfm: true }), input: markdownInput },
  base64: {
    label: "decode 16 MiB as MIME-wrapped base64",
    run: (api, input) => api.decode(input, { alphabet: "any", padding: "optional", ignoreWhitespace: true }),
    input: api => api.encode(bytesInput(), { alphabet: "standard", padding: true, lineLength: 76 }),
  },
  csv: {
    label: "toJson ≈4 MiB CSV (header, objects)",
    run: (api, input) => api.toJson(input, { delimiter: 44, quote: 34, hasHeader: true, flexible: false }, { pretty: false, headerNames: "reject" }),
    input: csvInput,
  },
  qr: {
    label: "PNG of a version-40 code (2,300 bytes at M, 8 px per module)",
    run: (api, input) => api.png(input, { ecLevel: "medium", minVersion: 1 }, { scale: 8, quietZone: 4, dark: 0xff, light: 0xffffffff }),
    input: () => "x".repeat(2300),
  },
  pdf: { label: "split a 200-page PDF into one file per page", run: (api, input) => api.split(input, ""), input: pdfInput },
};

// --- child mode: one fresh process per module so "cold" really is cold -----
if (args[0] === "--child") {
  const name = args[1];
  const entry = pathToFileURL(join(root, "dist/web/modules", name, MODULES[name].version, name + ".js")).href;
  const t0 = performance.now();
  const { api } = await import(entry);
  const init = performance.now() - t0;
  const w = WORKLOADS[name];
  const input = w.input(api);
  const t1 = performance.now();
  w.run(api, input);
  const first = performance.now() - t1;
  const warm = [];
  for (let i = 0; i < WARM_RUNS; i++) { const t = performance.now(); w.run(api, input); warm.push(performance.now() - t); }
  process.stdout.write(JSON.stringify({
    initMs: ms(init), firstRunMs: ms(first), warmMedianMs: ms(median(warm)),
    peakRssMiB: Math.round(process.resourceUsage().maxRSS / 1024),
  }));
  process.exit(0);
}

function filesIn(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap(e => e.isDirectory() ? filesIn(join(dir, e.name)) : [join(dir, e.name)]);
}
function sizes(name, version) {
  const component = join(root, "dist/components", name, version, name + ".wasm");
  const webDir = join(root, "dist/web/modules", name, version);
  if (!existsSync(component) || !existsSync(webDir)) throw new Error("Build " + name + " first: pnpm run build " + name);
  // What a browser downloads: the JS glue and core WASM (not .d.ts / package.json).
  const shipped = filesIn(webDir).filter(f => /\.(js|wasm)$/.test(f));
  let raw = 0, gzip = 0, brotli = 0;
  for (const f of shipped) {
    const data = readFileSync(f);
    raw += data.length; gzip += gzipSync(data, { level: 9 }).length; brotli += brotliCompressSync(data).length;
  }
  return {
    componentBytes: readFileSync(component).length,
    browserFiles: shipped.map(f => relative(webDir, f)).sort(),
    browserBytes: raw, browserGzipBytes: gzip, browserBrotliBytes: brotli,
  };
}

async function browserTimings() {
  let playwright, startStaticServer;
  try {
    playwright = await import("playwright");
    ({ startStaticServer } = await import("./static-server.mjs"));
  } catch (e) { return { skipped: "playwright unavailable: " + e.message }; }
  const { server, url } = await startStaticServer();
  let browser;
  try {
    browser = await playwright.chromium.launch();
    const result = { browser: "chromium " + browser.version() };
    // Submit → rendered result. Run 1 includes fetching, compiling and instantiating the module.
    const pages = {
      text: { path: "text-analyze/", prepare: async () => {}, done: "#result .stats" },
      image: {
        path: "image-convert/",
        prepare: async page => {
          await page.click("#sample");
          await page.locator("#file-name", { hasText: "toolkit-sample.png" }).waitFor();
          await page.selectOption("#format", "jpeg");
        },
        done: "#result a.download",
      },
    };
    for (const [module, p] of Object.entries(pages)) {
      const context = await browser.newContext();
      const page = await context.newPage();
      await page.goto(new URL(p.path, url).href);
      await p.prepare(page);
      const runs = [];
      for (let i = 0; i < 1 + WARM_RUNS; i++) {
        const t = await page.evaluate(async sel => {
          document.querySelector(sel)?.remove();
          const start = performance.now();
          document.getElementById("tool-form").requestSubmit();
          while (!document.querySelector(sel)) {
            if (document.querySelector("#result .error")) throw new Error(document.querySelector("#result .error").textContent);
            await new Promise(r => setTimeout(r, 2));
          }
          return performance.now() - start;
        }, p.done);
        runs.push(t);
      }
      result[module] = {
        page: p.path,
        coldMs: ms(runs[0]),
        warmMedianMs: ms(median(runs.slice(1))),
        workload: module === "text" ? "sample text (analyze)" : "640×360 sample PNG → JPEG",
      };
      await context.close();
    }
    return result;
  } catch (e) {
    return { skipped: "browser run failed: " + e.message };
  } finally {
    await browser?.close();
    server.close();
  }
}

function cliTimings() {
  const binary = process.env.TOOLKIT_BIN || join(root, "target/release", platform() === "win32" ? "toolkit.exe" : "toolkit");
  if (!existsSync(binary)) return { skipped: "CLI not built: cargo build --release -p toolkit-cli" };
  const dir = mkdtempSync(join(tmpdir(), "toolkit-metrics-"));
  try {
    const textFile = join(dir, "input.txt"), binFile = join(dir, "input.bin");
    const editedFile = join(dir, "edited.txt"), mdFile = join(dir, "input.md");
    writeFileSync(textFile, textInput());
    writeFileSync(binFile, bytesInput());
    writeFileSync(editedFile, editedText());
    writeFileSync(mdFile, markdownInput());
    const pdfFile = join(dir, "input.pdf");
    writeFileSync(pdfFile, pdfInput());
    const csvFile = join(dir, "input.csv");
    writeFileSync(csvFile, csvInput());
    const components = join(root, "dist/components");
    const cases = {
      text: ["text", "analyze", textFile, "--top", "10"],
      inspect: ["inspect", "file", binFile],
      image: ["image", "convert", join(root, "examples/sample.png"), "--format", "jpeg", "-o", "-"],
      hash: ["hash", "digest", binFile, "-a", "sha256", "-a", "blake3"],
      diff: ["diff", "compare", textFile, editedFile],
      encoding: ["encoding", "transcode", textFile, "--from", "utf-8", "--to", "utf-16le"],
      regex: ["regex", "find", textFile, "-p", "(\\p{L}+) (\\p{L}+)"],
      markdown: ["markdown", "html", mdFile],
      base64: ["base64", "encode", binFile, "--wrap", "76"],
      pdf: ["pdf", "page-count", pdfFile],
      csv: ["csv", "convert", csvFile, "--to-delimiter", "tab"],
      qr: ["qr", "svg", "--text", "https://example.com/"],
    };
    // Exit 1 is a negative result (texts differ), not a failure.
    const ok = { diff: [0, 1] };
    const result = {};
    for (const [module, cmd] of Object.entries(cases)) {
      const runs = [];
      for (let i = 0; i < 3; i++) {
        const t = performance.now();
        const r = spawnSync(binary, ["--components", components, ...cmd], { maxBuffer: 64 * 1024 * 1024 });
        if (!(ok[module] ?? [0]).includes(r.status)) return { skipped: module + " failed: " + r.stderr };
        runs.push(performance.now() - t);
      }
      // Each invocation compiles the component with Cranelift (no compilation cache yet).
      result[module] = { command: "toolkit " + cmd.slice(0, 2).join(" "), wallMedianMs: ms(median(runs)) };
    }
    return result;
  } finally { rmSync(dir, { recursive: true, force: true }); }
}

const report = {
  schema: 1,
  generatedAt: new Date().toISOString(),
  machine: { platform: platform(), release: release(), arch: arch(), cpu: cpus()[0]?.model, cpus: cpus().length, memoryGiB: Math.round(totalmem() / 1024 ** 3), node: process.version },
  modules: {},
};
for (const [name, { version }] of Object.entries(MODULES)) {
  const child = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--child", name], { encoding: "utf8" });
  if (child.status !== 0) throw new Error("metrics for " + name + " failed:\n" + child.stderr);
  report.modules[name] = { version, ...sizes(name, version), node: { workload: WORKLOADS[name].label, ...JSON.parse(child.stdout) } };
}
report.browser = args.includes("--no-browser") ? { skipped: "--no-browser" } : await browserTimings();
report.cli = args.includes("--no-cli") ? { skipped: "--no-cli" } : cliTimings();
writeFileSync(join(root, "dist/metrics.json"), JSON.stringify(report, null, 2) + "\n");

const kib = n => (n / 1024).toFixed(1) + " KiB";
const lines = [
  "Machine: " + [report.machine.cpu, report.machine.cpus + " CPUs", report.machine.memoryGiB + " GiB", report.machine.platform + "/" + report.machine.arch, "Node " + report.machine.node].join(", "),
  "",
  "| Module | Component | Browser JS+WASM (raw / gzip / brotli) | Node init | Node workload (first / warm median) | Peak RSS |",
  "| --- | --- | --- | --- | --- | --- |",
  ...Object.entries(report.modules).map(([n, m]) => `| ${n}@${m.version} | ${kib(m.componentBytes)} | ${kib(m.browserBytes)} / ${kib(m.browserGzipBytes)} / ${kib(m.browserBrotliBytes)} | ${m.node.initMs} ms | ${m.node.workload}: ${m.node.firstRunMs} / ${m.node.warmMedianMs} ms | ${m.node.peakRssMiB} MiB |`),
  "",
];
if (report.browser.skipped) lines.push("Browser: skipped (" + report.browser.skipped + ")");
else {
  lines.push("Browser (" + report.browser.browser + "), submit → rendered result:", "", "| Module | Page | Workload | Cold (first run) | Warm median |", "| --- | --- | --- | --- | --- |");
  for (const m of ["text", "image"]) { const b = report.browser[m]; lines.push(`| ${m} | ${b.page} | ${b.workload} | ${b.coldMs} ms | ${b.warmMedianMs} ms |`); }
}
lines.push("");
if (report.cli.skipped) lines.push("CLI: skipped (" + report.cli.skipped + ")");
else {
  lines.push("CLI (wall clock per invocation, includes component compilation):", "", "| Module | Command | Median |", "| --- | --- | --- |");
  for (const [m, c] of Object.entries(report.cli)) lines.push(`| ${m} | ${c.command} | ${c.wallMedianMs} ms |`);
}
console.log(lines.join("\n"));
console.log("\nWrote dist/metrics.json");
