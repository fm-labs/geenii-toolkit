import { Toolkit } from "./sdk.js";
import { moduleInfo } from "./catalog.js";
const $ = id => document.getElementById(id);
const select = q => document.querySelector(q);
const all = q => [...document.querySelectorAll(q)];
const labels = { text: "Text analysis", inspect: "File inspection", image: "Image tools" };
const statuses = { idle: "Not loaded", loading: "Loading…", ready: "Loaded", error: "Load / runtime error" };
const toolkit = new Toolkit({
  onStatus(module, status) {
    const badge = select('[data-status="' + module + '"]');
    badge.textContent = statuses[status];
    badge.dataset.state = status;
    select('[data-status-dot="' + module + '"]').dataset.state = status;
  },
});
const files = { inspect: null, image: null };
const copied = new Map();
const urls = new Map();
const busy = new Set();
const cancelled = new Set();

function element(tag, classes, text) {
  const node = document.createElement(tag);
  if (classes) node.className = classes;
  if (text !== undefined) node.textContent = String(text);
  return node;
}
function resetResult(module) {
  const previous = urls.get(module);
  if (previous) URL.revokeObjectURL(previous);
  urls.delete(module);
  copied.delete(module);
  select('[data-copy="' + module + '"]').hidden = true;
  const r = $(module + "-result");
  r.replaceChildren();
  return r;
}
function setCopy(module, text) {
  copied.set(module, text);
  select('[data-copy="' + module + '"]').hidden = false;
}
function jsonText(value) { return JSON.stringify(value, null, 2); }
function kv(rows) {
  const dl = element("dl", "kv");
  for (const [label, value, mono] of rows) {
    dl.append(element("dt", "", label), element("dd", mono ? "mono" : "", value));
  }
  return dl;
}
function formatBytes(n) { return n >= 1024 ** 2 ? (n / 1024 ** 2).toFixed(2) + " MiB" : n >= 1024 ? (n / 1024).toFixed(1) + " KiB" : n + " B"; }
function showError(module, e) { resetResult(module).append(element("div", "error", e.message || String(e))); }
function pending(module) {
  resetResult(module).append(element("div", "empty", "Working locally…"));
  busy.add(module);
  cancelled.delete(module);
  select("#" + module + "-form button[type=submit]").disabled = true;
  select('[data-cancel="' + module + '"]').hidden = false;
}
function finish(module) {
  busy.delete(module);
  cancelled.delete(module);
  select("#" + module + "-form button[type=submit]").disabled = false;
  select('[data-cancel="' + module + '"]').hidden = true;
}
async function run(module, fn) {
  if (busy.has(module)) return;
  pending(module);
  try { await fn(); }
  catch (e) { showError(module, e); }
  finally { finish(module); }
}
function selectTab(name) {
  for (const [key, title] of Object.entries(labels)) {
    $( "panel-" + key).hidden = name !== key;
    const nav = select('[data-tab="' + key + '"]');
    nav.classList.toggle("active", name === key);
    if (name === key) nav.setAttribute("aria-current", "page");
    else nav.removeAttribute("aria-current");
  }
  $("breadcrumb").textContent = labels[name];
}
all("[data-tab]").forEach(b => b.addEventListener("click", () => selectTab(b.dataset.tab)));
all("[data-cancel]").forEach(b => b.addEventListener("click", () => {
  cancelled.add(b.dataset.cancel);
  toolkit.cancel(b.dataset.cancel);
}));
all("[data-copy]").forEach(b => b.addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(copied.get(b.dataset.copy) ?? "");
    const old = b.textContent; b.textContent = "Copied";
    setTimeout(() => { b.textContent = old; }, 1200);
  } catch { b.textContent = "Clipboard unavailable"; }
}));

function setFile(module, file) {
  files[module] = file;
  $(module + "-name").textContent = file ? file.name + " · " + formatBytes(file.size) : "No file selected";
}
for (const module of ["inspect", "image"]) {
  const input = $(module + "-file");
  input.addEventListener("change", () => setFile(module, input.files[0] ?? null));
  const drop = input.closest(".file-drop");
  drop.addEventListener("dragover", e => { e.preventDefault(); drop.classList.add("dragging"); });
  drop.addEventListener("dragleave", () => drop.classList.remove("dragging"));
  drop.addEventListener("drop", e => {
    e.preventDefault(); drop.classList.remove("dragging");
    if (e.dataTransfer.files[0]) { input.value = ""; setFile(module, e.dataTransfer.files[0]); }
  });
}
async function inputBytes(module) {
  const file = files[module];
  if (!file) throw new Error("Choose a file or use the sample first.");
  if (file.size > moduleInfo(module).maxBytes) throw new Error("File exceeds " + formatBytes(moduleInfo(module).maxBytes));
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (cancelled.has(module)) throw new Error("Operation cancelled");
  return bytes;
}

const textSample = $("text-input").value;
$("sample-text").addEventListener("click", () => { $("text-input").value = textSample; });
$("text-operation").addEventListener("change", () => {
  const normalize = $("text-operation").value === "normalize";
  $("top-field").hidden = normalize;
  $("top-words").disabled = normalize;
  $("form-field").hidden = !normalize;
});
$("text-form").addEventListener("submit", e => {
  e.preventDefault();
  run("text", async () => {
    const input = $("text-input").value;
    if ($("text-operation").value === "normalize") {
      const value = await toolkit.run("text", "normalize", [input, $("normal-form").value]);
      const r = resetResult("text");
      r.append(element("h3", "", "Normalized text"), element("pre", "", value));
      setCopy("text", value);
    } else {
      const a = await toolkit.run("text", "analyze", [input, Number($("top-words").value)]);
      const r = resetResult("text");
      const stats = element("div", "stats");
      for (const [label, n] of [["UTF-8 bytes", a.bytes], ["Unicode scalars", a.scalars], ["Graphemes", a.graphemes], ["Words", a.words], ["Lines", a.lines], ["Unique words", a.uniqueWords]]) {
        const card = element("div", "stat");
        card.append(element("span", "", label), element("strong", "", n.toLocaleString()));
        stats.append(card);
      }
      r.append(stats, element("h3", "", "Most frequent words"));
      const freq = element("div", "frequency");
      for (const w of a.topWords) {
        const row = element("div", "frequency-row");
        const bar = element("div", "bar"); const fill = element("div");
        fill.style.width = (100 * w.count / a.topWords[0].count) + "%";
        bar.append(fill); row.append(element("span", "", w.word), bar, element("strong", "", w.count));
        freq.append(row);
      }
      if (!a.topWords.length) freq.append(element("p", "hint", "No words requested or found."));
      r.append(freq); setCopy("text", jsonText(a));
    }
  });
});
$("sample-inspect").addEventListener("click", () => {
  $("inspect-file").value = "";
  setFile("inspect", new File([JSON.stringify({ toolkit: "fieldkit", local: true, modules: ["text", "inspect", "image"] }, null, 2)], "sample.json", { type: "application/json" }));
});
$("inspect-form").addEventListener("submit", e => {
  e.preventDefault();
  run("inspect", async () => {
    const bytes = await inputBytes("inspect");
    const a = await toolkit.run("inspect", "file", [bytes], [bytes.buffer]);
    const r = resetResult("inspect");
    r.append(kv([["Size", formatBytes(a.bytes)], ["Likely type", a.kind], ["MIME", a.mime], ["Detection", a.detection], ["Valid UTF-8", a.validUtf8 ? "Yes" : "No"], ...a.details.map(d => [d.name, d.value])]));
    r.append(element("h3", "", "SHA-256"), element("pre", "", a.sha256), element("h3", "", "First 32 bytes (hex)"), element("pre", "", a.headerHex || "(empty)"));
    setCopy("inspect", jsonText(a));
  });
});
$("sample-image").addEventListener("click", async () => {
  // Generate an original fixture locally; no external image is fetched.
  const canvas = document.createElement("canvas"); canvas.width = 640; canvas.height = 360;
  const g = canvas.getContext("2d"); const gradient = g.createLinearGradient(0, 0, 640, 360);
  gradient.addColorStop(0, "#183a30"); gradient.addColorStop(1, "#bde5ba");
  g.fillStyle = gradient; g.fillRect(0, 0, 640, 360);
  g.fillStyle = "#e9f4e3"; g.beginPath(); g.arc(480, 120, 80, 0, Math.PI * 2); g.fill();
  g.fillStyle = "#326a4b"; g.beginPath(); g.moveTo(0, 360); g.lineTo(220, 100); g.lineTo(440, 360); g.fill();
  canvas.toBlob(blob => {
    if (blob) { $("image-file").value = ""; setFile("image", new File([blob], "fieldkit-sample.png", { type: "image/png" })); }
    else showError("image", new Error("Could not create sample image"));
  }, "image/png");
});
function imageFields() {
  const op = $("image-operation").value, probe = op === "probe";
  $("resize-row").hidden = op !== "resize";
  $("image-width").disabled = $("image-height").disabled = op !== "resize";
  $("format-row").hidden = probe;
  const quality = !probe && $("image-format").value === "jpeg";
  $("quality-field").hidden = !quality;
  $("image-quality").disabled = !quality;
}
$("image-operation").addEventListener("change", imageFields);
$("image-format").addEventListener("change", imageFields);
imageFields();
$("image-form").addEventListener("submit", e => {
  e.preventDefault();
  run("image", async () => {
    const op = $("image-operation").value, format = $("image-format").value;
    const width = Number($("image-width").value), height = Number($("image-height").value);
    const quality = format === "jpeg" ? Number($("image-quality").value) : 85;
    const originalName = files.image?.name ?? "image";
    const bytes = await inputBytes("image"), size = bytes.byteLength;
    const args = op === "probe" ? [bytes] : op === "resize" ? [bytes, width, height, format, quality] : [bytes, format, quality];
    if (op === "resize" && width * height > 16_000_000) throw new Error("Resize cannot exceed 16 megapixels");
    const output = await toolkit.run("image", op, args, [bytes.buffer]);
    const r = resetResult("image");
    if (op === "probe") {
      r.append(kv([["Width", output.width + " px"], ["Height", output.height + " px"], ["Format", output.format], ["Input size", formatBytes(size)]]));
      setCopy("image", jsonText(output));
    } else {
      const blob = new Blob([output], { type: "image/" + format });
      const url = URL.createObjectURL(blob); urls.set("image", url);
      const img = element("img", "output-image"); img.src = url; img.alt = "Converted image preview";
      r.append(img, kv([["Format", format], ["Input", formatBytes(size)], ["Output", formatBytes(output.byteLength)], ["Size change", ((output.byteLength - size) / Math.max(1, size) * 100).toFixed(1) + "%"]]));
      const link = element("a", "download", "Download image");
      link.href = url; link.download = originalName.replace(/\.[^.]*$/, "") + "." + (format === "jpeg" ? "jpg" : format);
      r.append(link);
    }
  });
});
window.addEventListener("pagehide", () => {
  toolkit.dispose();
  for (const url of urls.values()) URL.revokeObjectURL(url);
});
