import { $, createTool, element, filePicker, formatBytes, jsonText } from "../shared/ui.js";

const tool = createTool("hash");
const picker = filePicker(tool);
const LABELS = { sha256: "SHA-256", sha512: "SHA-512", blake3: "BLAKE3" };

$("sample").addEventListener("click", () => {
  picker.set(new File([new TextEncoder().encode("abc")], "abc.txt", { type: "text/plain" }));
});

function digestRow(algorithm, hex) {
  const row = element("div", "digest-row");
  const head = element("div", "digest-head");
  const copy = element("button", "link-button", "Copy");
  copy.type = "button";
  copy.addEventListener("click", () => navigator.clipboard.writeText(hex).then(
    () => { copy.textContent = "Copied"; }, () => { copy.textContent = "Clipboard unavailable"; }));
  head.append(element("span", "", LABELS[algorithm]), copy);
  row.dataset.algorithm = algorithm;
  row.append(head, element("pre", "digest", hex));
  return row;
}

tool.onSubmit(async () => {
  const algorithms = [...document.querySelectorAll("input[name=algorithm]:checked")].map(i => i.value);
  // First word only, so a pasted "<hex>  name" line works; the component checks the rest strictly.
  const expected = $("expected").value.trim().split(/\s+/)[0];
  if (!algorithms.length && !expected) throw new Error("Choose at least one digest or paste a checksum to verify.");
  const bytes = await picker.bytes(), size = bytes.byteLength, name = picker.name;

  // digestMany copies the buffer; verify (last call) may take ownership of it.
  const digests = algorithms.length ? await tool.call("digestMany", [bytes, algorithms]) : [];
  const verification = expected
    ? await tool.call("verify", [bytes, $("verify-algorithm").value, expected], [bytes.buffer])
    : undefined;

  const r = tool.reset();
  if (verification) {
    const ok = verification.matches;
    r.append(element("div", "verdict " + (ok ? "match" : "mismatch"),
      (ok ? "✓ Match: the file's " : "✗ No match: the file's ") + LABELS[verification.algorithm] + " checksum "
      + (ok ? "equals" : "differs from") + " the expected value."));
  }
  r.append(element("p", "hint", name + " · " + formatBytes(size)));
  const list = element("div", "digest-list");
  for (const d of digests) list.append(digestRow(d.algorithm, d.hex));
  if (verification && !digests.some(d => d.algorithm === verification.algorithm)) {
    list.append(digestRow(verification.algorithm, verification.actualHex));
  }
  r.append(list);
  tool.setCopy(jsonText({
    file: name, bytes: size,
    digests: digests.map(d => ({ algorithm: d.algorithm, hex: d.hex })),
    ...(verification && { verification }),
  }));
});
