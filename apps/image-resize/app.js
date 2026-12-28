import { $, createTool, filePicker } from "../shared/ui.js";
import { sampleImage, qualityControl, renderImage } from "../shared/image.js";

const tool = createTool("image");
const picker = filePicker(tool);
const quality = qualityControl();

$("sample").addEventListener("click", () => sampleImage().then(f => picker.set(f), tool.fail));

tool.onSubmit(async () => {
  const width = Number($("width").value), height = Number($("height").value);
  if (width * height > 16_000_000) throw new Error("Resize cannot exceed 16 megapixels");
  const format = $("format").value, q = quality(), name = picker.name;
  const bytes = await picker.bytes(), inputBytes = bytes.byteLength;
  // probe copies the buffer; resize transfers it (bytes is detached afterwards).
  const source = await tool.call("probe", [bytes]);
  const output = await tool.call("resize", [bytes, width, height, format, q], [bytes.buffer]);
  renderImage(tool, { output, format, source, target: { width, height }, inputBytes, name });
});
