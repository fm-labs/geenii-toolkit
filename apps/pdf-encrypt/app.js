import { $, createTool, filePicker, formatBytes, element, kv } from "../shared/ui.js";

const tool = createTool("pdf");
const picker = filePicker(tool);

/** A one-page PDF that reads "Confidential". */
function samplePdf() {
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
$("sample").addEventListener("click", () => picker.set(new File([samplePdf()], "sample.pdf", { type: "application/pdf" })));

const stem = name => name.replace(/\.pdf$/i, "") || "document";

tool.onSubmit(async () => {
  const user = $("user-password").value, owner = $("owner-password").value;
  if (user !== $("user-password-repeat").value) throw new Error("The two passwords to open do not match.");
  if (!user && !owner) throw new Error("Set a password to open, an owner password, or both.");
  const name = picker.name;
  const bytes = await picker.bytes(), size = bytes.byteLength;
  // The module accepts 64 MiB per call (for merging); one PDF is at most 16 MiB.
  if (size > 16 * 1024 ** 2) throw new Error("File exceeds " + formatBytes(16 * 1024 ** 2));
  const permissions = {};
  for (const box of document.querySelectorAll("input[name=allow]")) permissions[box.value] = box.checked;
  const cipher = $("cipher").value;
  // The component has no randomness of its own: salts, IVs and the file key come from here.
  const entropy = crypto.getRandomValues(new Uint8Array(32));
  const out = await tool.call("encrypt", [bytes, { userPassword: user, ownerPassword: owner, cipher, permissions }, entropy], [bytes.buffer]);
  const r = tool.reset();
  const denied = Object.values(permissions).filter(v => !v).length;
  r.append(kv([
    ["File", name],
    ["Encryption", cipher === "aes256" ? "AES-256" : "AES-128"],
    ["Opens with", user ? "password" : "no password (permissions protected)"],
    ["Restrictions", denied ? denied + " permission" + (denied === 1 ? "" : "s") + " withheld" : "none"],
    ["Output", formatBytes(out.byteLength)],
  ]));
  const file = stem(name) + "-protected.pdf";
  const link = element("a", "download", "Download " + file);
  link.href = tool.objectURL(new Blob([out], { type: "application/pdf" }));
  link.download = file;
  r.append(link);
});
