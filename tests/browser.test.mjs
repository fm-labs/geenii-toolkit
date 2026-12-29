// Real-browser smoke tests: the built microapps (dist/web) in headless browsers
// through Playwright, served with the production security headers (CSP included).
// No mocks: the pages load the Jco output and run the real components in workers.
//
//   pnpm run build && pnpm exec playwright install chromium && pnpm run test:browser
//   TOOLKIT_BROWSERS=chromium,firefox,webkit pnpm run test:browser
import { test, before, after, describe } from "node:test";
import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import * as playwright from "playwright";
import { WEB_ROOT, startStaticServer } from "../scripts/static-server.mjs";
import { MODULES } from "../apps/sdk/catalog.js";

const BROWSERS = (process.env.TOOLKIT_BROWSERS ?? "chromium").split(",").map(s => s.trim()).filter(Boolean);
const TIMEOUT = 30_000;

for (const name of Object.keys(MODULES)) {
  const entry = resolve(WEB_ROOT, "modules", name, MODULES[name].version, name + ".js");
  if (!existsSync(entry)) throw new Error("Build first: pnpm run build (missing " + entry + ")");
}

let server, base;
before(async () => ({ server, url: base } = await startStaticServer()));
after(() => new Promise(ok => server.close(ok)));

for (const browserName of BROWSERS) describe(browserName, () => {
  let browser;
  before(async () => {
    const type = playwright[browserName];
    if (!type?.launch) throw new Error("Unknown browser: " + browserName);
    browser = await type.launch();
  });
  after(() => browser?.close());

  /** Fresh context per test; records every request, response and CSP report. */
  async function open(path) {
    const context = await browser.newContext({ acceptDownloads: true });
    const requests = [], responses = [], violations = [];
    context.on("request", r => requests.push({ url: r.url(), method: r.method() }));
    context.on("response", r => responses.push({ url: r.url(), status: r.status(), type: r.headers()["content-type"] ?? "" }));
    const page = await context.newPage();
    page.setDefaultTimeout(TIMEOUT);
    page.on("console", m => { if (/content.security.policy/i.test(m.text())) violations.push(m.text()); });
    page.on("pageerror", e => violations.push("pageerror: " + e.message));
    await page.exposeFunction("__cspViolation", v => violations.push(v));
    await page.addInitScript(() => document.addEventListener("securitypolicyviolation",
      e => window.__cspViolation(e.violatedDirective + " " + e.blockedURI)));
    await page.goto(new URL(path, base).href);
    const moduleRequests = () => requests.filter(r => r.url.includes("/modules/")).map(r => new URL(r.url).pathname);
    const close = async () => {
      // Local-only processing: every request is a same-origin GET.
      for (const r of requests) {
        assert.equal(new URL(r.url).origin + "/", base, "unexpected origin: " + r.url);
        assert.equal(r.method, "GET", r.method + " " + r.url);
      }
      for (const r of responses) assert.ok(r.status < 400, r.status + " " + r.url);
      assert.deepEqual(violations, [], "CSP violations / page errors");
      await context.close();
    };
    return { page, requests, responses, moduleRequests, close };
  }
  const badge = page => page.locator("#module-state");
  const submit = page => page.locator("#tool-form button[type=submit]").click();
  const errorText = page => page.locator("#result .error").textContent();

  /** Only the named module's versioned folder was fetched, with correct MIME types. */
  function assertOnlyModule(s, module) {
    const paths = s.moduleRequests();
    const prefix = "/modules/" + module + "/" + MODULES[module].version + "/";
    assert.ok(paths.length > 0, "module " + module + " was never requested");
    for (const p of paths) assert.ok(p.startsWith(prefix), "unexpected module request " + p);
    const wasm = s.responses.filter(r => r.url.endsWith(".wasm"));
    assert.ok(wasm.length > 0, "no .wasm fetched");
    for (const r of wasm) assert.match(r.type, /^application\/wasm/, r.url);
    for (const r of s.responses.filter(r => r.url.endsWith(".js"))) assert.match(r.type, /^text\/javascript/, r.url);
  }

  test("launcher links every microapp and loads no module", async () => {
    const s = await open("./");
    const links = await s.page.locator(".launcher a").evaluateAll(as => as.map(a => a.getAttribute("href")));
    assert.deepEqual(links, ["text-analyze/", "text-normalize/", "image-convert/", "image-resize/", "text-diff/", "text-markdown/", "markdown-toc/", "text-regex/", "encoding-convert/", "hash-checksum/", "file-base64/", "pdf-split/", "pdf-merge/", "pdf-encrypt/", "pdf-decrypt/", "csv-convert/", "qr-code/"]);
    await s.page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await s.close();
  });

  test("text-analyze: lazy load, result, guest error, cancel and retry", async () => {
    const s = await open("text-analyze/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), [], "module loaded before first run");
    assert.equal(await badge(page).textContent(), "Not loaded");

    await submit(page);
    await page.locator("#result .stats").waitFor();
    assert.equal(await badge(page).textContent(), "Loaded");
    const words = await page.locator(".stat", { hasText: "Words" }).first().locator("strong").textContent();
    assert.ok(Number(words) > 10, "word count " + words);
    assert.ok(await page.locator(".frequency-row").count() > 0);
    assertOnlyModule(s, "text");

    // A guest-declared error (top > 100) is reported; the worker keeps working.
    await page.locator("#top-words").evaluate(el => { el.removeAttribute("max"); el.value = "101"; });
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.match(await errorText(page), /100/);

    // Cancel while the request is in flight, then retry on a fresh worker.
    await page.locator("#top-words").fill("5");
    await page.evaluate(() => { document.getElementById("tool-form").requestSubmit(); document.getElementById("cancel").click(); });
    await page.locator("#result .error").waitFor();
    assert.match(await errorText(page), /cancel/i);
    await submit(page);
    await page.locator("#result .stats").waitFor();
    assert.equal(await page.locator(".frequency-row").count(), 5);
    await s.close();
  });

  test("text-normalize: NFKC result", async () => {
    const s = await open("text-normalize/");
    const { page } = s;
    await page.locator("#text-input").fill("ＡＢＣ ①");
    await page.locator("#normal-form").selectOption("nfkc");
    await submit(page);
    await page.locator("#result pre").waitFor();
    assert.equal(await page.locator("#result pre").textContent(), "ABC 1");
    assertOnlyModule(s, "text");
    await s.close();
  });

  test("image-convert: sample to WebP with decodable download", async () => {
    const s = await open("image-convert/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await page.locator("#sample").click();
    await page.locator("#file-name", { hasText: "toolkit-sample.png" }).waitFor();
    await page.locator("#format").selectOption("webp");
    await submit(page);
    const link = page.locator("#result a.download");
    await link.waitFor();
    assert.equal(await link.getAttribute("download"), "toolkit-sample.webp");
    // The browser decodes the component's output.
    const size = await page.locator("#result img.output-image").evaluate(img => img.decode().then(() => [img.naturalWidth, img.naturalHeight]));
    assert.deepEqual(size, [640, 360]);
    // The download link saves a real WebP file. (Reading the blob with fetch is not
    // an option: the CSP's connect-src correctly blocks blob: URLs.)
    // Firefox opens WebP downloads with its built-in viewer by default: it saves the
    // file and then opens the saved file:// copy, which Playwright reports as a popup.
    const saved = Promise.race([
      page.waitForEvent("download").then(async d => {
        assert.equal(d.suggestedFilename(), "toolkit-sample.webp");
        return d.path();
      }),
      page.waitForEvent("popup").then(p => {
        const u = new URL(p.url());
        assert.equal(u.protocol, "file:");
        assert.match(u.pathname, /\.webp$/);
        return fileURLToPath(u);
      }),
    ]);
    await link.evaluate(a => a.click());
    const bytes = await readFile(await saved);
    assert.equal(bytes.subarray(0, 4).toString("latin1"), "RIFF");
    assert.equal(bytes.subarray(8, 12).toString("latin1"), "WEBP");
    assertOnlyModule(s, "image");
    await s.close();
  });

  test("text-diff: line rows from UTF-8 offsets, word marks, unified patch", async () => {
    const s = await open("text-diff/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await submit(page); // sample texts are preloaded
    await page.locator("#result .diff-lines").waitFor();
    const rows = await page.locator("#result .diff-row:not(.skip)").evaluateAll(rs =>
      rs.map(r => [r.classList[1], r.querySelector(".code").firstChild?.textContent ?? ""]));
    // Byte offsets after multi-byte text ("Grüße aus Köln") still slice exact lines.
    assert.deepEqual(rows.filter(([k]) => k !== "eq"), [
      ["del", "The quick brown fox"], ["ins", "The quick red fox"],
      ["del", "Line four"], ["ins", "Line six 🦊"],
    ]);
    assert.match(await page.locator("#result .verdict").textContent(), /\+2 \/ −2 lines/);

    await page.locator("#view").selectOption("word");
    await submit(page);
    await page.locator("#result .diff-inline").waitFor();
    assert.deepEqual(await page.locator("#result .diff-inline del").allTextContents(), ["brown", "four", "five"]);
    assert.deepEqual(await page.locator("#result .diff-inline ins").allTextContents(), ["red", "five", "six 🦊"]);

    await page.locator("#view").selectOption("unified");
    await submit(page);
    await page.locator("#result .diff-patch").waitFor();
    const patch = await page.locator("#result .diff-patch").textContent();
    assert.match(patch, /^--- original\n\+\+\+ changed\n@@ -1,5 \+1,5 @@\n/);
    assert.equal(await page.locator("#result a.download").getAttribute("download"), "changes.patch");

    await page.locator("#old-text").fill("same\r\n");
    await page.locator("#new-text").fill("same\n");
    await page.locator("#view").selectOption("line");
    await page.locator("#ignore-cr").check();
    await submit(page);
    await page.locator("#result .verdict.match").waitFor();
    assertOnlyModule(s, "diff");
    await s.close();
  });

  test("text-markdown: sandboxed preview with no raw HTML or unsafe links; warnings", async () => {
    const s = await open("text-markdown/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await submit(page);
    const frame = page.locator("#result iframe.markdown-preview");
    await frame.waitFor();
    assert.equal(await frame.getAttribute("sandbox"), "");
    const doc = page.frameLocator("#result iframe.markdown-preview");
    assert.equal(await doc.locator("h1").textContent(), "Release notes");
    assert.equal(await doc.locator("script").count(), 0);
    assert.equal(await doc.locator("a", { hasText: "A suspicious link" }).getAttribute("href"), "#");
    assert.equal(await doc.locator("input[type=checkbox][checked]").count(), 2);
    assert.match(await doc.locator("body").textContent(), /<script>alert/); // shown as text
    // The preview stylesheet loaded under the inherited CSP.
    assert.equal(await doc.locator("table th").first().evaluate(el => getComputedStyle(el).borderTopStyle), "solid");
    const warnings = await page.locator("#result .md-warnings li").allTextContents();
    assert.deepEqual(warnings, ["Line 3: no definition for [missing]", "1 unsafe link(s) blocked", "1 raw HTML piece(s) shown as text"]);
    assert.deepEqual(await page.locator("#result .md-outline li").allTextContents(), ["Release notes", "Checklist"]);
    assertOnlyModule(s, "markdown");
    await s.close();
  });

  test("markdown-toc: nested tree, anchors, level range, copyable Markdown", async () => {
    const s = await open("markdown-toc/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await submit(page);
    await page.locator("#result .toc-tree").waitFor();
    // Default range H1–H3: "Exit codes" (H4) is left out.
    assert.deepEqual(await page.locator("#result .toc-tree > li > ul > li > .toc-text").allTextContents(),
      ["Install", "Usage", "Usage", "Setext heading", "Grüße & FAQ?"]);
    assert.deepEqual(await page.locator("#result .toc-tree .toc-anchor").allTextContents(),
      ["#toolkit-guide", "#install", "#with-docker", "#from-source", "#usage", "#command-line", "#usage-1", "#setext-heading", "#grüße--faq"]);
    assert.match(await page.locator("#result pre.toc-markdown").textContent(), /^- \[Toolkit guide\]\(#toolkit-guide\)\n  - \[Install\]\(#install\)\n    - \[With Docker\]/);
    assert.equal(await page.locator("#copy").isHidden(), false);
    await page.locator("#max-level").selectOption("4");
    await submit(page);
    await page.locator("#result .toc-anchor", { hasText: "#exit-codes" }).waitFor();
    await page.locator("#min-level").selectOption("5");
    await submit(page);
    await page.locator("#result .error").waitFor();
    assertOnlyModule(s, "markdown");
    await s.close();
  });

  test("text-regex: highlights from UTF-8 offsets, captures, replace, pattern error", async () => {
    const s = await open("text-regex/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await submit(page); // sample text and pattern are preloaded
    await page.locator("#result .regex-hl").waitFor();
    assert.deepEqual(await page.locator("#result .regex-hl mark").allTextContents(), ["2026-12-29", "2027-01-02"]);
    // Text around marks is intact (multi-byte characters before the first match).
    assert.equal(await page.locator("#result .regex-hl").textContent(), await page.locator("#text-input").inputValue());
    assert.match(await page.locator("#result .match-table").textContent(), /year=2026/);

    await page.locator("#mode").selectOption("replace");
    await submit(page);
    await page.locator("#result .regex-output").waitFor();
    assert.equal(await page.locator("#result .regex-output").textContent(), "Grüße aus Köln, 29.12.2026.\nRelease 02.01.2027 ✓\nNo date here 👩‍💻\n");

    await page.locator("#mode").selectOption("find");
    await page.locator("#pattern").fill("(unclosed");
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.match(await errorText(page), /unclosed group/);
    assertOnlyModule(s, "regex");
    await s.close();
  });

  test("encoding-convert: Windows-1252 sample to UTF-16LE with BOM; strict error", async () => {
    const s = await open("encoding-convert/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await page.locator("#sample").click();
    await page.locator("#file-name", { hasText: "legacy-windows-1252.txt" }).waitFor();
    await page.locator("#to").selectOption("UTF-16LE");
    await page.locator("#write-bom").check();
    await submit(page);
    await page.locator("#result .encoding-preview").waitFor();
    assert.equal(await page.locator("#result .encoding-preview").textContent(), "Grüße, Café – 10 €\n");
    const link = page.locator("#result a.download");
    assert.equal(await link.getAttribute("download"), "legacy-windows-1252.utf-16le.txt");
    const saved = Promise.race([
      page.waitForEvent("download").then(d => d.path()),
      page.waitForEvent("popup").then(p => fileURLToPath(p.url())),
    ]);
    await link.evaluate(a => a.click());
    const bytes = await readFile(await saved);
    assert.deepEqual([...bytes.subarray(0, 6)], [0xff, 0xfe, 0x47, 0x00, 0x72, 0x00]);
    assert.equal(new TextDecoder("utf-16le").decode(bytes.subarray(2)), "Grüße, Café – 10 €\n");

    // The same bytes are not valid UTF-8: strict decoding stops at byte 2 (0xFC).
    await page.locator("#from").selectOption("UTF-8");
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.match(await errorText(page), /Invalid UTF-8 byte sequence \(at byte 2\)/);
    assertOnlyModule(s, "encoding");
    await s.close();
  });

  test("hash-checksum: digests, verify match/mismatch, structured error position", async () => {
    const ABC_SHA256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const ABC_BLAKE3 = "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85";
    const s = await open("hash-checksum/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await page.locator("#sample").click();
    await page.locator("#file-name", { hasText: "abc.txt" }).waitFor();
    await submit(page);
    await page.locator("#result .digest-row").first().waitFor();
    const rows = await page.locator("#result .digest-row").evaluateAll(rs => rs.map(r => [r.dataset.algorithm, r.querySelector("pre").textContent]));
    assert.deepEqual(rows, [["sha256", ABC_SHA256], ["blake3", ABC_BLAKE3]]);

    // A pasted "<HEX>  name" line verifies (first word, either case).
    await page.locator("#expected").fill(ABC_SHA256.toUpperCase() + "  abc.txt");
    await submit(page);
    await page.locator("#result .verdict.match").waitFor();

    await page.locator("#expected").fill(ABC_BLAKE3);
    await submit(page);
    await page.locator("#result .verdict.mismatch").waitFor(); // blake3 digest vs SHA-256 type

    // Malformed hex: the guest's structured error and byte position reach the page.
    await page.locator("#expected").fill("0x" + ABC_SHA256.slice(2));
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.match(await errorText(page), /hexadecimal.*\(at byte 1\)$/);
    assertOnlyModule(s, "hash");
    await s.close();
  });

  test("file-base64: encode a file, data URL, decode back to a download, error position", async () => {
    const SAMPLE_B64 = "R3LDvMOfZSDwn5GLCg=="; // "Grüße 👋\n"
    const s = await open("file-base64/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await page.locator("#sample").click();
    await page.locator("#file-name", { hasText: "greeting.txt" }).waitFor();
    await submit(page);
    await page.locator("#result pre.base64-output").waitFor();
    assert.equal(await page.locator("#result pre.base64-output").textContent(), SAMPLE_B64);

    await page.locator("#format").selectOption("data-url");
    await page.locator("#media-type").fill("text/plain;charset=utf-8");
    await submit(page);
    await page.locator("#result pre.base64-output", { hasText: "data:" }).waitFor();
    assert.equal(await page.locator("#result pre.base64-output").textContent(), "data:text/plain;charset=utf-8;base64," + SAMPLE_B64);

    // Decode: the sample data URL becomes a text download.
    await page.locator("input[name=mode][value=decode]").check();
    await page.locator("#sample").click();
    await submit(page);
    await page.locator("#result a.download").waitFor();
    assert.equal(await page.locator("#result pre.encoding-preview").textContent(), "Grüße 👋\n");
    const [download] = await Promise.all([page.waitForEvent("download"), page.locator("#result a.download").click()]);
    assert.equal(download.suggestedFilename(), "decoded.txt");
    assert.equal(await readFile(await download.path(), "utf8"), "Grüße 👋\n");

    // Malformed Base64: the guest's byte offset reaches the page. Any non-ASCII character is
    // itself the first error, so the second case uses a later ASCII offending character.
    await page.locator("#b64-input").fill("é Zm9v!");
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.match(await errorText(page), /U\+00E9 is not a base64 character \(at byte 0\)$/);
    await page.locator("#b64-input").fill("Zm9vYmFy!");
    await submit(page);
    await page.locator("#result .error", { hasText: "'!'" }).waitFor();
    assert.match(await errorText(page), /\(at byte 8\)$/);
    assertOnlyModule(s, "base64");
    await s.close();
  });

  test("pdf-split: one file per page, ranges and groups as downloads; range error position", async () => {
    const s = await open("pdf-split/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await page.locator("#sample").click();
    await page.locator("#file-name", { hasText: "sample.pdf" }).waitFor();
    const names = () => page.locator("#result .pdf-parts a.download").allTextContents();
    await submit(page);
    await page.locator("#result .pdf-parts a.download").first().waitFor();
    assert.deepEqual(await names(), ["sample-1.pdf", "sample-2.pdf", "sample-3.pdf"]);

    await page.locator("input[name=mode][value=ranges]").check();
    await page.locator("#ranges").fill("2-3, 1");
    await submit(page);
    await page.locator("#result .pdf-parts a.download", { hasText: "sample-2-3.pdf" }).waitFor();
    assert.deepEqual(await names(), ["sample-2-3.pdf", "sample-1.pdf"]);
    const [download] = await Promise.all([page.waitForEvent("download"), page.locator("#result a.download").first().click()]);
    assert.equal(download.suggestedFilename(), "sample-2-3.pdf");
    const pdf = await readFile(await download.path(), "latin1");
    assert.ok(pdf.startsWith("%PDF-") && pdf.includes("(Page 2)") && pdf.includes("(Page 3)") && !pdf.includes("(Page 1)"));

    await page.locator("input[name=mode][value=every]").check();
    await page.locator("#every").fill("2");
    await submit(page);
    await page.locator("#result .pdf-parts a.download", { hasText: "sample-1-2.pdf" }).waitFor();
    assert.deepEqual(await names(), ["sample-1-2.pdf", "sample-3.pdf"]);

    await page.locator("input[name=mode][value=ranges]").check();
    await page.locator("#ranges").fill("1, 7");
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.equal(await errorText(page), "Page 7 does not exist; the document has 3 pages (at byte 3)");
    assertOnlyModule(s, "pdf");
    await s.close();
  });

  test("pdf-merge: sample files merged in order with a page selection; reorder; range error names the file", async () => {
    const s = await open("pdf-merge/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await page.locator("#sample").click();
    await page.locator("#file-name", { hasText: "2 files" }).waitFor();
    const merged = async () => {
      await submit(page);
      const link = page.locator("#result a.download");
      await link.waitFor();
      const [download] = await Promise.all([page.waitForEvent("download"), link.click()]);
      assert.equal(download.suggestedFilename(), "merged.pdf");
      const pdf = await readFile(await download.path(), "latin1");
      assert.ok(pdf.startsWith("%PDF-"));
      return [...pdf.matchAll(/\(([AB]) page (\d)\)/g)].map(m => m[1] + m[2]).sort();
    };
    // Sample: a.pdf (3 pages) and b.pdf with pages "2, 1".
    assert.deepEqual(await merged(), ["A1", "A2", "A3", "B1", "B2"]);

    // Move b.pdf up and take only its page 2, and only page 3 of a.pdf.
    await page.locator("#merge-files li").nth(1).getByRole("button", { name: "Move up: b.pdf" }).click();
    assert.deepEqual(await page.locator("#merge-files .merge-file-name").allTextContents(), ["b.pdf", "a.pdf"]);
    await page.getByLabel("Pages of b.pdf").fill("2");
    await page.getByLabel("Pages of a.pdf").fill("3");
    assert.deepEqual(await merged(), ["A3", "B2"]);

    await page.getByRole("button", { name: "Remove: b.pdf" }).click();
    await page.getByLabel("Pages of a.pdf").fill("1, 4");
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.equal(await errorText(page), "File 1: Page 4 does not exist; the document has 3 pages (at byte 3)");
    assertOnlyModule(s, "pdf");
    await s.close();
  });

  test("pdf-encrypt: sample protected with AES-256 and AES-128, permissions, password errors", async () => {
    const s = await open("pdf-encrypt/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await page.locator("#sample").click();
    await page.locator("#file-name", { hasText: "sample.pdf" }).waitFor();
    // Mismatched passwords are caught before the module is called.
    await page.locator("#user-password").fill("open sesame");
    await page.locator("#user-password-repeat").fill("open sesam");
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.equal(await errorText(page), "The two passwords to open do not match.");
    await page.locator("#user-password-repeat").fill("open sesame");
    await page.getByLabel("Copy text and images").uncheck();
    const encrypted = async () => {
      await submit(page);
      const link = page.locator("#result a.download");
      await link.waitFor();
      const [download] = await Promise.all([page.waitForEvent("download"), link.click()]);
      assert.equal(download.suggestedFilename(), "sample-protected.pdf");
      return readFile(await download.path(), "latin1");
    };
    const aes256 = await encrypted();
    assert.ok(aes256.startsWith("%PDF-1.7") && /\/Encrypt \d+ 0 R/.test(aes256), "encrypted");
    assert.ok(aes256.includes("/V 5") && aes256.includes("/R 6") && !aes256.includes("Confidential"));
    const p = Number(/\/P (-?\d+)/.exec(aes256)[1]);
    assert.ok((p & 4) && !(p & 16), "print allowed, copy denied: " + p);
    assert.match(await page.locator("#result").innerText(), /1 permission withheld/);
    // A second run uses fresh randomness: same settings, different bytes.
    assert.notEqual(await encrypted(), aes256);
    await page.locator("#cipher").selectOption("aes128");
    const aes128 = await encrypted();
    assert.ok(aes128.startsWith("%PDF-1.6") && aes128.includes("/V 4") && aes128.includes("/AESV2"));
    // The module rejects AES-128 passwords outside Latin-1.
    await page.locator("#user-password").fill("pass ✓");
    await page.locator("#user-password-repeat").fill("pass ✓");
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.match(await errorText(page), /Latin-1/);
    assertOnlyModule(s, "pdf");
    await s.close();
  });

  test("pdf-decrypt: sample unlocked, wrong and missing password, file from pdf-encrypt", async () => {
    const s = await open("pdf-decrypt/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    // The sample is protected on the spot with the password "sample".
    await page.locator("#sample").click();
    await page.locator("#file-name", { hasText: "sample-protected.pdf" }).waitFor();
    assert.equal(await page.locator("#password").inputValue(), "sample");
    await page.locator("#password").fill("wrong");
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.equal(await errorText(page), "The password is incorrect");
    await page.locator("#password").fill("");
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.match(await errorText(page), /needs a password/);
    await page.locator("#password").fill("sample");
    await submit(page);
    const link = page.locator("#result a.download");
    await link.waitFor();
    const summary = await page.locator("#result").innerText();
    assert.match(summary, /AES-256/);
    assert.match(summary, /owner password/);
    assert.match(summary, /Restrictions removed\s+copy/);
    const [download] = await Promise.all([page.waitForEvent("download"), link.click()]);
    assert.equal(download.suggestedFilename(), "sample-unlocked.pdf");
    const plain = await readFile(await download.path(), "latin1");
    assert.ok(plain.startsWith("%PDF-") && !plain.includes("/Encrypt") && plain.includes("(Confidential)"));
    // An unencrypted file is refused.
    await page.locator("#file-input").setInputFiles({ name: "plain.pdf", mimeType: "application/pdf", buffer: Buffer.from(plain, "latin1") });
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.match(await errorText(page), /not encrypted/);
    assertOnlyModule(s, "pdf");
    await s.close();
  });

  test("csv-convert: summary, paginated table, JSON and formula-safe TSV downloads, ragged-row error", async () => {
    const s = await open("csv-convert/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await page.locator("#sample").click();
    await page.locator("#file-name", { hasText: "people.csv" }).waitFor();
    await submit(page);
    await page.locator("#result a.download").waitFor();
    assert.equal(await page.locator("#result .csv-page").textContent(), "Rows 1–4 of 4");
    assert.deepEqual(await page.locator("#result .csv-table thead th").allTextContents(), ["#", "id", "name", "city", "note"]);
    assert.equal(await page.locator("#result .csv-table tbody tr").nth(2).locator("td").nth(4).textContent(), "Two\nlines");
    assert.match(await page.locator("#result .csv-warnings").textContent(), /1 cells start with =/);
    let [download] = await Promise.all([page.waitForEvent("download"), page.locator("#result a.download").click()]);
    assert.equal(download.suggestedFilename(), "people.json");
    const rows = JSON.parse(await readFile(await download.path(), "utf8"));
    assert.deepEqual(rows[1], { id: "2", name: "Grace Hopper", city: "New York", note: 'Said "It\'s easier to ask forgiveness"' });

    await page.locator("#output").selectOption("tsv");
    await page.locator("#formula-safe").check();
    await submit(page);
    await page.locator("#result a.download", { hasText: "people.tsv" }).waitFor();
    [download] = await Promise.all([page.waitForEvent("download"), page.locator("#result a.download").click()]);
    const tsv = await readFile(await download.path(), "utf8");
    assert.equal(tsv.split("\n").at(-2), "4\tKatherine Johnson\tHampton\t'=1+1");

    // 120 semicolon-separated rows: three pages of 50.
    const big = "n;sq\n" + Array.from({ length: 120 }, (_, i) => i + ";" + i * i).join("\n") + "\n";
    await page.locator("#file-input").setInputFiles({ name: "squares.csv", mimeType: "text/csv", buffer: Buffer.from(big) });
    await page.locator("#delimiter").selectOption("59");
    await page.locator("#output").selectOption("none");
    await submit(page);
    await page.locator("#result .csv-page", { hasText: "Rows 1–50 of 120" }).waitFor();
    await page.locator("#result .csv-pager button", { hasText: "Next" }).click();
    await page.locator("#result .csv-page", { hasText: "Rows 51–100 of 120" }).waitFor();
    await page.locator("#result .csv-pager button", { hasText: "Next" }).click();
    await page.locator("#result .csv-page", { hasText: "Rows 101–120 of 120" }).waitFor();
    assert.deepEqual(await page.locator("#result .csv-table tbody tr").last().locator("td").allTextContents(), ["120", "119", "14161"]);
    assert.equal(await page.locator("#result .csv-pager button", { hasText: "Next" }).isDisabled(), true);
    assert.equal(await page.locator("#result a.download").count(), 0);

    // Ragged rows: the guest's byte offset reaches the page unless allowed.
    await page.locator("#file-input").setInputFiles({ name: "ragged.csv", mimeType: "text/csv", buffer: Buffer.from("a;b\n1\n") });
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.equal(await errorText(page), "Record 2 (line 2) has 1 fields but the first record has 2; allow ragged rows (flexible) to accept it (at byte 4)");
    await page.locator("#flexible").check();
    await submit(page);
    await page.locator("#result .csv-page", { hasText: "Rows 1–1 of 1" }).waitFor();
    assert.equal(await page.locator("#result .csv-missing").count(), 1);
    assertOnlyModule(s, "csv");
    await s.close();
  });

  test("qr-code: preview, info, PNG and SVG downloads, warnings, too-long error", async () => {
    const s = await open("qr-code/");
    const { page } = s;
    await page.waitForLoadState("networkidle");
    assert.deepEqual(s.moduleRequests(), []);
    await submit(page);
    await page.locator("#result img.qr-preview").waitFor();
    // https://example.com/ at M: version 2 (25 modules) + 2×4 margin, 8 px each.
    const size = await page.locator("#result img.qr-preview").evaluate(img => img.decode().then(() => [img.naturalWidth, img.naturalHeight]));
    assert.deepEqual(size, [264, 264]);
    assert.match(await page.locator("#result .kv").textContent(), /2 · 25 × 25 modules/);
    let [download] = await Promise.all([page.waitForEvent("download"), page.locator("#result a.download", { hasText: "PNG" }).click()]);
    assert.equal(download.suggestedFilename(), "example.com.png");
    assert.equal((await readFile(await download.path())).subarray(1, 4).toString("latin1"), "PNG");
    [download] = await Promise.all([page.waitForEvent("download"), page.locator("#result a.download", { hasText: "SVG" }).click()]);
    assert.equal(download.suggestedFilename(), "example.com.svg");
    assert.match(await readFile(await download.path(), "utf8"), /^<svg xmlns="http:\/\/www.w3.org\/2000\/svg" version="1.1" width="264" height="264"/);
    assert.equal(await page.locator("#result .qr-warnings").count(), 0);

    // Sample (Wi-Fi), high error correction, small margin, inverted colors: warnings.
    await page.locator("#sample").click();
    await page.locator("#ec-level").selectOption("high");
    await page.locator("#quiet-zone").fill("1");
    await page.locator("#dark").fill("#ffffff");
    await page.locator("#light").fill("#000000");
    await submit(page);
    await page.locator("#result .qr-warnings").waitFor();
    const warnings = await page.locator("#result .qr-warnings li").allTextContents();
    assert.equal(warnings.length, 2);
    assert.match(warnings[1], /inverted/);
    assert.match(await page.locator("#result .kv").textContent(), /High \(H\)/);

    await page.locator("#text-input").fill("x".repeat(1300));
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.match(await errorText(page), /does not fit in a QR code at error correction level high \(H\)/);
    assertOnlyModule(s, "qr");
    await s.close();
  });

  test("image-resize: exact dimensions; invalid file reports an error", async () => {
    const s = await open("image-resize/");
    const { page } = s;
    await page.locator("#sample").click();
    await page.locator("#file-name", { hasText: "toolkit-sample.png" }).waitFor();
    await page.locator("#width").fill("320");
    await page.locator("#height").fill("100");
    await page.locator("#format").selectOption("png");
    await submit(page);
    await page.locator("#result img.output-image").waitFor();
    const size = await page.locator("#result img.output-image").evaluate(img => img.decode().then(() => [img.naturalWidth, img.naturalHeight]));
    assert.deepEqual(size, [320, 100]);

    await page.locator("#file-input").setInputFiles({ name: "broken.png", mimeType: "image/png", buffer: Buffer.from("not an image") });
    await submit(page);
    await page.locator("#result .error").waitFor();
    assert.ok((await errorText(page)).length > 0);
    assertOnlyModule(s, "image");
    await s.close();
  });
});
