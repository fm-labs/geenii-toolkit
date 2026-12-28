import { $, createTool, filePicker } from "../shared/ui.js";
import { sampleImage, qualityControl, renderImage } from "../shared/image.js";

const tool = createTool("image");
const picker = filePicker(tool);
const quality = qualityControl();

$("sample").addEventListener("click", () => sampleImage().then(f => picker.set(f), tool.fail));

tool.onSubmit(async () => {
  const format = $("format").value, q = quality(), name = picker.name;
  const bytes = await picker.bytes(), inputBytes = bytes.byteLength;
  // probe copies the buffer; convert transfers it (bytes is detached afterwards).
  const source = await tool.call("probe", [bytes]);
  const output = await tool.call("convert", [bytes, format, q], [bytes.buffer]);
  renderImage(tool, { output, format, source, target: source, inputBytes, name });
});
