import { $, createTool, element, filePicker, formatBytes, kv } from "../shared/ui.js";
import { ENCODINGS } from "../shared/encodings.js";

const tool = createTool("encoding");
const picker = filePicker(tool);
const PREVIEW_CHARS = 20_000;
const BOMS = { utf8: "UTF-8", utf16le: "UTF-16LE", utf16be: "UTF-16BE" };

for (const id of ["from", "to"]) {
  const select = $(id);
  for (const { name, label } of ENCODINGS) select.append(new Option(label, name));
}
$("from").value = "windows-1252";
$("to").value = "UTF-8";

// Sample: "Grüße, Café – 10 €" saved as Windows-1252 (bytes built here, nothing fetched).
$("sample").addEventListener("click", () => {
  const bytes = new Uint8Array([0x47, 0x72, 0xfc, 0xdf, 0x65, 0x2c, 0x20, 0x43, 0x61, 0x66, 0xe9, 0x20, 0x96, 0x20, 0x31, 0x30, 0x20, 0x80, 0x0a]);
  picker.set(new File([bytes], "legacy-windows-1252.txt", { type: "text/plain" }));
  $("from").value = "windows-1252";
});

const extension = name => name.replace(/\.[^.]*$/, "");

tool.onSubmit(async () => {
  const from = $("from").value, to = $("to").value, name = picker.name;
  const decodeOptions = { policy: $("decode-policy").value, bom: $("sniff-bom").checked ? "sniff" : "remove" };
  const encodeOptions = { policy: $("encode-policy").value, writeBom: $("write-bom").checked };
  const bytes = await picker.bytes(), inputBytes = bytes.byteLength;

  // decode (for the preview and BOM facts) copies; encode takes the decoded text.
  const decoded = await tool.call("decode", [bytes, from, decodeOptions]);
  const encoded = await tool.call("encode", [decoded.text, to, encodeOptions]);

  const r = tool.reset();
  const replaced = decoded.replacements + encoded.replacements;
  if (replaced) r.append(element("div", "verdict mismatch", replaced + " character(s) were replaced. Check the source encoding."));
  const preview = decoded.text.length > PREVIEW_CHARS ? decoded.text.slice(0, PREVIEW_CHARS) + "\n…" : decoded.text;
  r.append(element("pre", "encoding-preview", preview), kv([
    ["Read as", decoded.encoding + (decoded.encoding !== from && decoded.bom ? " (from its BOM)" : "")],
    ["BOM", decoded.bom ? BOMS[decoded.bom] + (decoded.bomRemoved ? ", removed" : ", kept as text") : "none"],
    ["Saved as", encoded.encoding + (encoded.bomWritten ? " with BOM" : "")],
    ["Size", formatBytes(inputBytes) + " → " + formatBytes(encoded.bytes.byteLength)],
  ]));
  const link = element("a", "download", "Download " + encoded.encoding + " file");
  link.href = tool.objectURL(new Blob([encoded.bytes], { type: "application/octet-stream" }));
  link.download = extension(name) + "." + encoded.encoding.toLowerCase() + ".txt";
  r.append(link);
  tool.setCopy(decoded.text);
});
