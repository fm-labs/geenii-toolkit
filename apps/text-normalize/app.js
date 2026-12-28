import { $, createTool, element, kv, formatBytes, textSample } from "../shared/ui.js";

const tool = createTool("text");
const text = textSample("sample", "text-input");
const utf8 = s => new TextEncoder().encode(s).length;

tool.onSubmit(async () => {
  const input = text(), form = $("normal-form").value;
  const value = await tool.call("normalize", [input, form]);
  const r = tool.reset();
  r.append(
    kv([
      ["Form", form.toUpperCase()],
      ["Changed", value === input ? "No" : "Yes"],
      ["Input", formatBytes(utf8(input)) + " · " + [...input].length + " scalars"],
      ["Output", formatBytes(utf8(value)) + " · " + [...value].length + " scalars"],
    ]),
    element("pre", "", value),
  );
  tool.setCopy(value);
});
