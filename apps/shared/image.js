// Helpers shared by the image-convert and image-resize microapps.
import { $, element, kv, formatBytes } from "./ui.js";

/** Generate an original PNG fixture locally; no external image is fetched. */
export function sampleImage() {
  const canvas = document.createElement("canvas"); canvas.width = 640; canvas.height = 360;
  const g = canvas.getContext("2d"); const gradient = g.createLinearGradient(0, 0, 640, 360);
  gradient.addColorStop(0, "#183a30"); gradient.addColorStop(1, "#bde5ba");
  g.fillStyle = gradient; g.fillRect(0, 0, 640, 360);
  g.fillStyle = "#e9f4e3"; g.beginPath(); g.arc(480, 120, 80, 0, Math.PI * 2); g.fill();
  g.fillStyle = "#326a4b"; g.beginPath(); g.moveTo(0, 360); g.lineTo(220, 100); g.lineTo(440, 360); g.fill();
  return new Promise((resolve, reject) => canvas.toBlob(blob => blob
    ? resolve(new File([blob], "fieldkit-sample.png", { type: "image/png" }))
    : reject(new Error("Could not create sample image")), "image/png"));
}

/** Show the JPEG quality field only for JPEG output. Returns the quality to send. */
export function qualityControl() {
  const format = $("format"), field = $("quality-field"), input = $("quality");
  const update = () => {
    const jpeg = format.value === "jpeg";
    field.hidden = !jpeg;
    input.disabled = !jpeg;
  };
  format.addEventListener("change", update);
  update();
  // The component validates 1..100 even for lossless targets.
  return () => format.value === "jpeg" ? Number(input.value) : 85;
}

const describe = i => i.width + " × " + i.height + " px · " + i.format;

/** Preview, before/after facts and a download link for an encoded image. */
export function renderImage(tool, { output, format, source, target, inputBytes, name }) {
  const r = tool.reset();
  const url = tool.objectURL(new Blob([output], { type: "image/" + format }));
  const img = element("img", "output-image");
  img.src = url; img.alt = "Output image preview";
  const change = ((output.byteLength - inputBytes) / Math.max(1, inputBytes) * 100).toFixed(1) + "%";
  r.append(img, kv([
    ["Source", describe(source)],
    ["Output", describe({ ...target, format })],
    ["Input size", formatBytes(inputBytes)],
    ["Output size", formatBytes(output.byteLength)],
    ["Size change", change],
  ]));
  const link = element("a", "download", "Download image");
  link.href = url;
  link.download = name.replace(/\.[^.]*$/, "") + "." + (format === "jpeg" ? "jpg" : format);
  r.append(link);
}
