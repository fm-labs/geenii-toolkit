import { $, createTool, element, formatBytes, kv } from "../shared/ui.js";

const tool = createTool("pdf");
const MiB = 1024 ** 2;
const MAX_FILE = 16 * MiB, MAX_TOTAL = 64 * MiB, MAX_FILES = 100;

/** Files to merge, in order: { file, pages } where pages is the range text ("" = all). */
let entries = [];
const list = $("merge-files"), input = $("file-input"), drop = input.closest(".file-drop");

function render() {
  const total = entries.reduce((sum, e) => sum + e.file.size, 0);
  $("file-name").textContent = entries.length
    ? entries.length + " file" + (entries.length === 1 ? "" : "s") + " · " + formatBytes(total)
    : "No files selected";
  list.replaceChildren(...entries.map((entry, i) => {
    const item = element("li");
    const name = element("span", "merge-file-name", entry.file.name);
    const meta = element("span", "merge-file-meta", formatBytes(entry.file.size));
    const pages = element("input", "merge-pages");
    pages.type = "text";
    pages.placeholder = "all pages";
    pages.autocomplete = "off";
    pages.spellcheck = false;
    pages.value = entry.pages;
    pages.setAttribute("aria-label", "Pages of " + entry.file.name);
    pages.addEventListener("input", () => { entry.pages = pages.value; });
    const button = (label, title, disabled, action) => {
      const b = element("button", "link-button", label);
      b.type = "button";
      b.title = title;
      b.setAttribute("aria-label", title + ": " + entry.file.name);
      b.disabled = disabled;
      b.addEventListener("click", () => { action(); render(); });
      return b;
    };
    const swap = j => { [entries[i], entries[j]] = [entries[j], entries[i]]; };
    item.append(name, meta, pages,
      button("↑", "Move up", i === 0, () => swap(i - 1)),
      button("↓", "Move down", i === entries.length - 1, () => swap(i + 1)),
      button("✕", "Remove", false, () => entries.splice(i, 1)));
    return item;
  }));
}

function add(files) {
  for (const file of files) entries.push({ file, pages: "" });
  render();
}
input.addEventListener("change", () => { add(input.files); input.value = ""; });
drop.addEventListener("dragover", e => { e.preventDefault(); drop.classList.add("dragging"); });
drop.addEventListener("dragleave", () => drop.classList.remove("dragging"));
drop.addEventListener("drop", e => {
  e.preventDefault(); drop.classList.remove("dragging");
  add(e.dataTransfer.files);
});

/** A PDF of `count` pages whose page n reads "<label> page n". */
function samplePdf(label, count) {
  const objects = [null, "<< /Type /Catalog /Pages 2 0 R >>", "",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"];
  const kids = [];
  for (let n = 1; n <= count; n++) {
    const content = "BT /F1 36 Tf 72 720 Td (" + label + " page " + n + ") Tj ET";
    kids.push(objects.length + " 0 R");
    objects.push("<< /Type /Page /Parent 2 0 R /Contents " + (objects.length + 1) + " 0 R >>",
      "<< /Length " + content.length + " >>\nstream\n" + content + "\nendstream");
  }
  objects[2] = "<< /Type /Pages /Kids [" + kids.join(" ") + "] /Count " + count + " /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> >>";
  let pdf = "%PDF-1.4\n";
  const offsets = [];
  objects.forEach((body, id) => { if (id) { offsets[id] = pdf.length; pdf += id + " 0 obj\n" + body + "\nendobj\n"; } });
  const xref = pdf.length;
  pdf += "xref\n0 " + objects.length + "\n0000000000 65535 f \n"
    + offsets.slice(1).map(o => String(o).padStart(10, "0") + " 00000 n \n").join("")
    + "trailer\n<< /Size " + objects.length + " /Root 1 0 R >>\nstartxref\n" + xref + "\n%%EOF\n";
  return new File([new TextEncoder().encode(pdf)], label.toLowerCase() + ".pdf", { type: "application/pdf" });
}
$("sample").addEventListener("click", () => {
  entries = [{ file: samplePdf("A", 3), pages: "" }, { file: samplePdf("B", 2), pages: "2, 1" }];
  render();
});

tool.onSubmit(async () => {
  if (!entries.length) throw new Error("Add PDFs or use the sample first.");
  if (entries.length > MAX_FILES) throw new Error("At most " + MAX_FILES + " files can be merged at once.");
  const big = entries.find(e => e.file.size > MAX_FILE);
  if (big) throw new Error(big.file.name + " exceeds " + formatBytes(MAX_FILE));
  const total = entries.reduce((sum, e) => sum + e.file.size, 0);
  if (total > MAX_TOTAL) throw new Error("The files total " + formatBytes(total) + "; at most " + formatBytes(MAX_TOTAL) + " can be merged at once.");
  const inputs = [];
  for (const e of entries) inputs.push({ bytes: new Uint8Array(await e.file.arrayBuffer()), pages: e.pages });
  if (tool.cancelled) throw new Error("Operation cancelled");
  const merged = await tool.call("merge", [inputs], inputs.map(i => i.bytes.buffer));
  const r = tool.reset();
  r.append(kv([["Files", String(entries.length)], ["Input", formatBytes(total)], ["Output", formatBytes(merged.byteLength)]]));
  const link = element("a", "download", "Download merged.pdf");
  link.href = tool.objectURL(new Blob([merged], { type: "application/pdf" }));
  link.download = "merged.pdf";
  r.append(link);
});
