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
    assert.deepEqual(links, ["text-analyze/", "text-normalize/", "image-convert/", "image-resize/"]);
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
