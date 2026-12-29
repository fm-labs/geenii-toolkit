import { $, createTool, filePicker, formatBytes, element, kv } from "../shared/ui.js";

const tool = createTool("pdf");
const picker = filePicker(tool);

const SAMPLE_PASSWORD = "sample";
const PERMISSIONS = [["print", "print"], ["printHighQuality", "print in high quality"], ["copy", "copy"],
  ["modify", "edit"], ["annotate", "comment"], ["fillForms", "fill in forms"],
  ["assemble", "insert, rotate or delete pages"], ["accessibility", "screen readers"]];

/** A one-page PDF that reads "Confidential". */
function plainPdf() {
  const content = "BT /F1 36 Tf 72 720 Td (Confidential) Tj ET";
  const objects = [null, "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [4 0 R] /Count 1 /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> >>",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    "<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>",
    "<< /Length " + content.length + " >>\nstream\n" + content + "\nendstream"];
  let pdf = "%PDF-1.4\n";
  const offsets = [];
  objects.forEach((body, id) => { if (id) { offsets[id] = pdf.length; pdf += id + " 0 obj\n" + body + "\nendobj\n"; } });
  const xref = pdf.length;
  pdf += "xref\n0 " + objects.length + "\n0000000000 65535 f \n"
    + offsets.slice(1).map(o => String(o).padStart(10, "0") + " 00000 n \n").join("")
    + "trailer\n<< /Size " + objects.length + " /Root 1 0 R >>\nstartxref\n" + xref + "\n%%EOF\n";
  return new TextEncoder().encode(pdf);
}

// The sample is protected on the spot (by the same module) with the password "sample",
// printing allowed and copying withheld.
$("sample").addEventListener("click", async () => {
  try {
    const permissions = Object.fromEntries(PERMISSIONS.map(([key]) => [key, key !== "copy"]));
    const locked = await tool.call("encrypt", [plainPdf(), { userPassword: SAMPLE_PASSWORD, ownerPassword: "", cipher: "aes256", permissions },
      crypto.getRandomValues(new Uint8Array(32))]);
    picker.set(new File([locked], "sample-protected.pdf", { type: "application/pdf" }));
    $("password").value = SAMPLE_PASSWORD;
  } catch (e) { tool.fail(e); }
});

/** "report-protected.pdf" → "report-unlocked.pdf". */
const outputName = name => (name.replace(/\.pdf$/i, "").replace(/-protected$/, "") || "document") + "-unlocked.pdf";
const METHODS = { aes256: "AES-256", aes128: "AES-128", rc4: "RC4" };
const OPENED = { "no-password": "no password needed", "user-password": "password to open", "owner-password": "owner password" };

tool.onSubmit(async () => {
  const name = picker.name;
  const bytes = await picker.bytes();
  // The module accepts 64 MiB per call (for merging); one PDF is at most 16 MiB.
  if (bytes.byteLength > 16 * 1024 ** 2) throw new Error("File exceeds " + formatBytes(16 * 1024 ** 2));
  const d = await tool.call("decrypt", [bytes, $("password").value], [bytes.buffer]);
  const r = tool.reset();
  const lifted = PERMISSIONS.filter(([key]) => !d.permissions[key]).map(([, label]) => label);
  r.append(kv([
    ["File", name],
    ["Was encrypted with", METHODS[d.method.tag] + (d.method.tag === "rc4" ? " " + d.method.val + "-bit" : "")],
    ["Opened with", OPENED[d.openedWith]],
    ["Restrictions removed", lifted.length ? lifted.join(", ") : "none"],
    ["Output", formatBytes(d.bytes.byteLength)],
  ]));
  const file = outputName(name);
  const link = element("a", "download", "Download " + file);
  link.href = tool.objectURL(new Blob([d.bytes], { type: "application/pdf" }));
  link.download = file;
  r.append(link);
});
