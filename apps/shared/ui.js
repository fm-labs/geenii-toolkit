// Shared page wiring for the microapps. Each page owns exactly one Toolkit and
// talks to exactly one WASM module; nothing is loaded until the form is submitted.
//
// Expected element ids on every page: tool-form, result, copy, cancel, module-state.
// Pages with a file input also provide file-input (inside a .file-drop label) and file-name.
import { Toolkit } from "../sdk/sdk.js";
import { moduleInfo } from "../sdk/catalog.js";

export const $ = id => document.getElementById(id);
export const jsonText = value => JSON.stringify(value, null, 2);

export function element(tag, classes, text) {
  const node = document.createElement(tag);
  if (classes) node.className = classes;
  if (text !== undefined) node.textContent = String(text);
  return node;
}
export function kv(rows) {
  const dl = element("dl", "kv");
  for (const [label, value, mono] of rows) {
    dl.append(element("dt", "", label), element("dd", mono ? "mono" : "", value));
  }
  return dl;
}
export function formatBytes(n) {
  return n >= 1024 ** 2 ? (n / 1024 ** 2).toFixed(2) + " MiB" : n >= 1024 ? (n / 1024).toFixed(1) + " KiB" : n + " B";
}

const STATUS = { idle: "Not loaded", loading: "Loading…", ready: "Loaded", error: "Load / runtime error" };

/** Wire the page for one module. Returns helpers for the page's own app.js. */
export function createTool(module) {
  moduleInfo(module);
  const form = $("tool-form"), result = $("result"), copy = $("copy"), cancel = $("cancel"), badge = $("module-state");
  const submit = form.querySelector("button[type=submit]");
  const toolkit = new Toolkit({
    onStatus(_module, status) {
      badge.textContent = STATUS[status];
      badge.dataset.state = status;
    },
  });
  let busy = false, cancelled = false, copyText = "", url = null;

  function reset() {
    if (url) URL.revokeObjectURL(url);
    url = null;
    copyText = "";
    copy.hidden = true;
    result.replaceChildren();
    return result;
  }
  function fail(e) {
    // Structured guest errors can point at a byte position in the input.
    const at = Number.isInteger(e?.offset) ? " (at byte " + e.offset + ")" : "";
    reset().append(element("div", "error", (e?.message || String(e)) + at));
  }

  cancel.addEventListener("click", () => { cancelled = true; toolkit.cancel(module); });
  copy.addEventListener("click", async () => {
    const label = copy.textContent;
    try {
      await navigator.clipboard.writeText(copyText);
      copy.textContent = "Copied";
    } catch { copy.textContent = "Clipboard unavailable"; }
    setTimeout(() => { copy.textContent = label; }, 1200);
  });
  window.addEventListener("pagehide", () => { toolkit.dispose(); if (url) URL.revokeObjectURL(url); });

  return {
    module,
    get cancelled() { return cancelled; },
    reset,
    fail,
    setCopy(text) { copyText = text; copy.hidden = false; },
    /** Object URL owned by the result pane; revoked on the next reset. */
    objectURL(blob) {
      if (url) URL.revokeObjectURL(url);
      url = URL.createObjectURL(blob);
      return url;
    },
    call(operation, args, transfer) { return toolkit.run(module, operation, args, transfer); },
    onSubmit(fn) {
      form.addEventListener("submit", async e => {
        e.preventDefault();
        if (busy) return;
        busy = true; cancelled = false;
        reset().append(element("div", "empty", "Working locally…"));
        submit.disabled = true; cancel.hidden = false;
        try { await fn(); } catch (err) { fail(err); }
        finally { busy = false; submit.disabled = false; cancel.hidden = true; }
      });
    },
  };
}

/** File input + drag-and-drop target, bounded by the module's byte limit. */
export function filePicker(tool) {
  const input = $("file-input"), name = $("file-name"), drop = input.closest(".file-drop");
  const { maxBytes } = moduleInfo(tool.module);
  let file = null;
  const show = f => {
    file = f;
    name.textContent = f ? f.name + " · " + formatBytes(f.size) : "No file selected";
  };
  input.addEventListener("change", () => show(input.files[0] ?? null));
  drop.addEventListener("dragover", e => { e.preventDefault(); drop.classList.add("dragging"); });
  drop.addEventListener("dragleave", () => drop.classList.remove("dragging"));
  drop.addEventListener("drop", e => {
    e.preventDefault(); drop.classList.remove("dragging");
    if (e.dataTransfer.files[0]) { input.value = ""; show(e.dataTransfer.files[0]); }
  });
  return {
    set(f) { input.value = ""; show(f); },
    get name() { return file?.name ?? "file"; },
    /** MIME type the browser reports for the file ("" when unknown). */
    get type() { return file?.type ?? ""; },
    async bytes() {
      if (!file) throw new Error("Choose a file or use the sample first.");
      if (file.size > maxBytes) throw new Error("File exceeds " + formatBytes(maxBytes));
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (tool.cancelled) throw new Error("Operation cancelled");
      return bytes;
    },
  };
}

/** "Load sample" restores the textarea's initial content. */
export function textSample(buttonId, textareaId) {
  const area = $(textareaId), initial = area.value;
  $(buttonId).addEventListener("click", () => { area.value = initial; });
  return () => area.value;
}
