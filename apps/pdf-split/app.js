import { $, createTool, element, filePicker, formatBytes, kv } from "../shared/ui.js";

const tool = createTool("pdf");
const picker = filePicker(tool);

const mode = () => document.querySelector("input[name=mode]:checked").value;
function showMode() {
  $("ranges-field").hidden = mode() !== "ranges";
  $("every-field").hidden = mode() !== "every";
}
for (const radio of document.querySelectorAll("input[name=mode]")) radio.addEventListener("change", showMode);
showMode();

/** A three-page PDF whose pages read "Page 1", "Page 2", "Page 3". */
function samplePdf() {
  const objects = [null, "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [4 0 R 6 0 R 8 0 R] /Count 3 /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> >>",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"];
  for (let n = 1; n <= 3; n++) {
    const content = "BT /F1 36 Tf 72 720 Td (Page " + n + ") Tj ET";
    objects.push("<< /Type /Page /Parent 2 0 R /Contents " + (objects.length + 1) + " 0 R >>",
      "<< /Length " + content.length + " >>\nstream\n" + content + "\nendstream");
  }
  let pdf = "%PDF-1.4\n";
  const offsets = [];
  objects.forEach((body, id) => { if (id) { offsets[id] = pdf.length; pdf += id + " 0 obj\n" + body + "\nendobj\n"; } });
  const xref = pdf.length;
  pdf += "xref\n0 " + objects.length + "\n0000000000 65535 f \n"
    + offsets.slice(1).map(o => String(o).padStart(10, "0") + " 00000 n \n").join("")
    + "trailer\n<< /Size " + objects.length + " /Root 1 0 R >>\nstartxref\n" + xref + "\n%%EOF\n";
  return new TextEncoder().encode(pdf);
}
$("sample").addEventListener("click", () => picker.set(new File([samplePdf()], "sample.pdf", { type: "application/pdf" })));

// One object URL per output file; all revoked before the next run and when leaving.
let urls = [];
const revoke = () => { for (const u of urls) URL.revokeObjectURL(u); urls = []; };
window.addEventListener("pagehide", revoke);
const stem = name => name.replace(/\.pdf$/i, "") || "document";

tool.onSubmit(async () => {
  revoke();
  const name = picker.name;
  const bytes = await picker.bytes(), size = bytes.byteLength;
  // The module accepts 64 MiB per call (for merging); one PDF is at most 16 MiB.
  if (size > 16 * 1024 ** 2) throw new Error("File exceeds " + formatBytes(16 * 1024 ** 2));
  let parts;
  if (mode() === "every") {
    const n = Number($("every").value);
    if (!Number.isInteger(n) || n < 1) throw new Error("Pages per file must be a whole number of at least 1.");
    parts = await tool.call("splitEvery", [bytes, n], [bytes.buffer]);
  } else {
    parts = await tool.call("split", [bytes, mode() === "ranges" ? $("ranges").value : ""], [bytes.buffer]);
  }
  const r = tool.reset();
  const total = parts.reduce((sum, p) => sum + p.bytes.byteLength, 0);
  r.append(kv([["File", name], ["Input", formatBytes(size)], ["Output", parts.length + " file" + (parts.length === 1 ? "" : "s") + " · " + formatBytes(total)]]));
  const list = element("ul", "pdf-parts");
  for (const p of parts) {
    const pages = p.firstPage === p.lastPage ? String(p.firstPage) : p.firstPage + "-" + p.lastPage;
    const file = stem(name) + "-" + pages + ".pdf";
    const url = URL.createObjectURL(new Blob([p.bytes], { type: "application/pdf" }));
    urls.push(url);
    const link = element("a", "download", file);
    link.href = url;
    link.download = file;
    const count = p.lastPage - p.firstPage + 1;
    const item = element("li");
    item.append(link, element("span", "pdf-part-meta", (count === 1 ? "page " : "pages ") + pages + " · " + formatBytes(p.bytes.byteLength)));
    list.append(item);
  }
  r.append(list);
});
