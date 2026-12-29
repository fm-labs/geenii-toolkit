import { $, createTool, element, kv, formatBytes } from "../shared/ui.js";

const tool = createTool("qr");
const SAMPLE = "WIFI:T:WPA;S:Café Gäste;P:correct horse battery staple;;";
const EC_NAMES = { low: "Low (L)", medium: "Medium (M)", quartile: "Quartile (Q)", high: "High (H)" };
const MODES = { numeric: "digits", alphanumeric: "upper-case letters and digits", byte: "bytes" };
$("sample").addEventListener("click", () => { $("text-input").value = SAMPLE; });
$("transparent").addEventListener("change", () => { $("light").disabled = $("transparent").checked; });

// The result pane owns one object URL (tool.objectURL); the SVG link gets its own.
let svgUrl = null;
const releaseSvg = () => { if (svgUrl) URL.revokeObjectURL(svgUrl); svgUrl = null; };
window.addEventListener("pagehide", releaseSvg);

// "#rrggbb" (+ alpha 0-255) → 0xRRGGBBAA as an unsigned 32-bit number.
const rgba = (hex, alpha = 255) => (parseInt(hex.slice(1), 16) * 256 + alpha) >>> 0;
// WCAG relative luminance of "#rrggbb".
function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map(c => c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function integer(id) {
  const input = $(id), value = Number(input.value);
  if (!Number.isInteger(value) || value < Number(input.min) || value > Number(input.max)) {
    throw new Error($(id).labels[0].textContent + " must be a whole number from " + input.min + " to " + input.max + ".");
  }
  return value;
}
function link(href, name, label) {
  const a = element("a", "download", label);
  a.href = href;
  a.download = name;
  return a;
}
const fileStem = text => (text.match(/^https?:\/\/([^/?#]+)/i)?.[1] ?? "qr-code").replace(/[^\w.-]+/g, "-").slice(0, 60);

tool.onSubmit(async () => {
  const text = $("text-input").value;
  if (!text) throw new Error("Enter some text or a link first.");
  const options = { ecLevel: $("ec-level").value, minVersion: integer("min-version") };
  const transparent = $("transparent").checked;
  const style = {
    scale: integer("scale"), quietZone: integer("quiet-zone"),
    dark: rgba($("dark").value), light: rgba($("light").value, transparent ? 0 : 255),
  };
  const m = await tool.call("encode", [text, options]);
  const svg = await tool.call("svg", [text, options, style]);
  const png = await tool.call("png", [text, options, style]);

  const warnings = [];
  if (style.quietZone < 4) warnings.push("The margin is under 4 modules; some scanners need the full margin.");
  if (!transparent) {
    const [d, l] = [luminance($("dark").value), luminance($("light").value)];
    if (d > l) warnings.push("The dark color is lighter than the light color: many scanners cannot read inverted codes.");
    else if ((l + 0.05) / (d + 0.05) < 4) warnings.push("Low contrast between the colors: the code may not scan reliably.");
  } else if (luminance($("dark").value) > 0.4) {
    warnings.push("The dark color is light: on a transparent background the code only scans when placed on something lighter still. Use a darker color.");
  }

  releaseSvg();
  const r = tool.reset();
  const preview = element("img", "qr-preview");
  preview.src = tool.objectURL(new Blob([png], { type: "image/png" }));
  preview.alt = "QR code for the entered text";
  if (transparent) preview.classList.add("qr-transparent");
  r.append(element("div", "qr-frame"));
  r.lastChild.append(preview);
  if (warnings.length) {
    const ul = element("ul", "md-warnings qr-warnings");
    for (const w of warnings) ul.append(element("li", "", w));
    r.append(ul);
  }
  const bytes = new TextEncoder().encode(text).length;
  const px = (m.size + 2 * style.quietZone) * style.scale;
  r.append(kv([
    ["Version", m.version + " · " + m.size + " × " + m.size + " modules"],
    ["Error correction", EC_NAMES[m.ecLevel]],
    ["Content", formatBytes(bytes) + " as " + [...new Set(m.segments.map(s => MODES[s.mode]))].join(", ")],
    ["Capacity used", Math.round(100 * m.dataBits / m.capacityBits) + " %"],
    ["PNG", px + " × " + px + " px · " + formatBytes(png.byteLength)],
  ]));
  svgUrl = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  const stem = fileStem(text);
  const actions = element("div", "actions qr-downloads");
  actions.append(link(preview.src, stem + ".png", "Download PNG"), link(svgUrl, stem + ".svg", "Download SVG"));
  r.append(actions);
  tool.setCopy(svg);
});
