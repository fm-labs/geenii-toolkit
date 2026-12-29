import { $, createTool, element, filePicker, formatBytes, kv } from "../shared/ui.js";

const tool = createTool("base64");
const picker = filePicker(tool);
const PREVIEW_CHARS = 20_000;
const HEX_PREVIEW = 64;
const EXTENSIONS = {
  "image/png": "png", "image/jpeg": "jpg", "image/gif": "gif", "image/webp": "webp", "image/svg+xml": "svg",
  "application/pdf": "pdf", "application/json": "json", "application/zip": "zip", "text/plain": "txt",
  "text/html": "html", "text/css": "css", "text/csv": "csv", "text/javascript": "js", "audio/mpeg": "mp3", "font/woff2": "woff2",
};
// "Grüße 👋" + newline: multi-byte UTF-8 on purpose.
const SAMPLE_TEXT = "Grüße 👋\n";
const SAMPLE_DATA_URL = "data:text/plain;charset=utf-8;base64,R3LDvMOfZSDwn5GLCg==";

const mode = () => document.querySelector("input[name=mode]:checked").value;
function showMode() {
  const decoding = mode() === "decode";
  $("encode-options").hidden = decoding;
  $("decode-options").hidden = !decoding;
  $("file-hint").textContent = decoding ? "A text file with Base64 or a data URL · up to 48 MiB" : "Any file type · up to 48 MiB";
}
for (const radio of document.querySelectorAll("input[name=mode]")) radio.addEventListener("change", showMode);
showMode();

$("sample").addEventListener("click", () => {
  if (mode() === "decode") $("b64-input").value = SAMPLE_DATA_URL;
  else picker.set(new File([new TextEncoder().encode(SAMPLE_TEXT)], "greeting.txt", { type: "text/plain" }));
});

const stem = name => name.replace(/\.(b64|base64|txt)$/i, "").replace(/\.[^.]*$/, "") || "decoded";
const essence = mediaType => mediaType.split(";")[0].trim().toLowerCase();
const preview = text => text.length > PREVIEW_CHARS ? text.slice(0, PREVIEW_CHARS) + "\n…" : text;
const hex = bytes => [...bytes.subarray(0, HEX_PREVIEW)].map(b => b.toString(16).padStart(2, "0")).join(" ")
  + (bytes.byteLength > HEX_PREVIEW ? " …" : "");

function download(blob, name, label) {
  const link = element("a", "download", label);
  link.href = tool.objectURL(blob);
  link.download = name;
  return link;
}

async function encode() {
  const format = $("format").value, name = picker.name;
  // File.type is what the browser guessed from the extension; may be empty.
  const mediaType = $("media-type").value.trim() || picker.type || "";
  const bytes = await picker.bytes(), size = bytes.byteLength;
  const text = format === "data-url"
    ? await tool.call("encodeDataUrl", [bytes, mediaType], [bytes.buffer])
    : await tool.call("encode", [bytes, {
      alphabet: format === "url-safe" ? "url-safe" : "standard",
      padding: $("padding").checked,
      lineLength: Number($("wrap").value),
    }], [bytes.buffer]);

  const r = tool.reset();
  r.append(element("pre", "encoding-preview base64-output", preview(text)), kv([
    ["File", name],
    ["Format", $("format").selectedOptions[0].textContent],
    ["Size", formatBytes(size) + " → " + formatBytes(text.length) + " (" + text.length.toLocaleString("en") + " characters)"],
  ]));
  r.append(download(new Blob([text], { type: "text/plain" }), name + (format === "data-url" ? ".dataurl.txt" : ".b64.txt"), "Download as text file"));
  tool.setCopy(text);
}

async function decode() {
  let input = $("b64-input").value, source = "pasted text";
  if (!input.trim()) {
    const bytes = await picker.bytes();
    try { input = new TextDecoder("utf-8", { fatal: true }).decode(bytes); }
    catch { throw new Error("The chosen file is not UTF-8 text. Choose a file containing Base64 text."); }
    source = picker.name;
  }
  const dataUrl = /^[\x00-\x20]*data:/i.test(input);
  let bytes, rows, mediaType;
  if (dataUrl) {
    const d = await tool.call("decodeDataUrl", [input]);
    bytes = d.bytes; mediaType = d.mediaType;
    rows = [["Media type", d.mediaType, true], ["Payload", d.base64 ? "Base64" : "Percent-encoded"]];
  } else {
    const d = await tool.call("decode", [input, {
      alphabet: $("alphabet").value, padding: $("pad-policy").value, ignoreWhitespace: $("ignore-whitespace").checked,
    }]);
    bytes = d.bytes; mediaType = "";
    rows = [["Alphabet", d.alphabet === "url-safe" ? "URL-safe (- _)" : "Standard (+ /)"],
      ["Padding", d.padded ? "yes" : "none"], ["Whitespace skipped", d.whitespace]];
  }

  const r = tool.reset();
  let text;
  try { text = new TextDecoder("utf-8", { fatal: true }).decode(bytes); } catch { text = undefined; }
  if (text !== undefined && bytes.byteLength) r.append(element("pre", "encoding-preview", preview(text)));
  r.append(kv([
    ["Source", source],
    ...rows,
    ["Size", formatBytes(bytes.byteLength)],
    ["Content", text === undefined ? "binary" : bytes.byteLength ? "UTF-8 text" : "empty"],
    ["First bytes", hex(bytes) || "—", true],
  ]));
  const ext = EXTENSIONS[essence(mediaType)] ?? (text !== undefined ? "txt" : "bin");
  const name = (source === "pasted text" ? "decoded" : stem(source)) + "." + ext;
  r.append(download(new Blob([bytes], { type: essence(mediaType) || "application/octet-stream" }), name, "Download " + name));
  if (text !== undefined) tool.setCopy(text);
}

tool.onSubmit(() => mode() === "decode" ? decode() : encode());
