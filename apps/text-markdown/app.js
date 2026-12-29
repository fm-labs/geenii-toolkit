import { $, createTool, element, kv } from "../shared/ui.js";

const tool = createTool("markdown");
const PREVIEW_CSS = new URL("../shared/markdown-preview.css", import.meta.url).href;

function loadSample() {
  $("text-input").value = [
    "# Release notes", "",
    "Grüße! This release adds **five** tools. See the [guide][docs] and the [changelog][missing].", "",
    "## Checklist", "",
    "- [x] Hash files", "- [x] Compare texts", "- [ ] Write the blog post", "",
    "| Tool | Size |", "|:-----|-----:|", "| hash | 80 KB |", "| diff | 280 KB |", "",
    "```rust", "fn main() {", "    println!(\"hi\");", "}", "```", "",
    "<script>alert('raw HTML is never run')</script>", "",
    "[A suspicious link](javascript:alert(1))", "",
    "[docs]: ../", "",
  ].join("\n");
}
$("sample").addEventListener("click", loadSample);
loadSample();

/**
 * A frame with sandbox="" runs no scripts, has an opaque origin and cannot navigate
 * the page; it also inherits this page's CSP. The HTML comes from the component,
 * which never passes raw HTML or unsafe URLs through.
 */
function preview(html) {
  const frame = element("iframe", "markdown-preview");
  frame.setAttribute("sandbox", "");
  frame.title = "Rendered Markdown";
  frame.srcdoc = `<!doctype html><html><head><meta charset="utf-8"><link rel="stylesheet" href="${PREVIEW_CSS}"></head><body>${html}</body></html>`;
  return frame;
}

function outline(info) {
  const list = element("ol", "md-outline");
  for (const h of info.headings) {
    const li = element("li", "level-" + h.level, h.text);
    li.title = "Line " + h.line;
    list.append(li);
  }
  return list;
}

tool.onSubmit(async () => {
  const input = $("text-input").value;
  const options = { rawHtml: $("raw-html").value, gfm: $("dialect").value === "gfm" };
  const info = await tool.call("analyze", [input]);
  const rendered = await tool.call("toHtml", [input, options]);
  const out = tool.reset();
  const warnings = [];
  for (const u of info.undefinedReferences) warnings.push(`Line ${u.line}: no definition for [${u.label}]`);
  if (rendered.blockedUrls) warnings.push(rendered.blockedUrls + " unsafe link(s) blocked");
  if (rendered.rawHtml) warnings.push(rendered.rawHtml + " raw HTML piece(s) " + (options.rawHtml === "drop" ? "removed" : "shown as text"));
  if (warnings.length) {
    const box = element("ul", "md-warnings");
    for (const w of warnings) box.append(element("li", "", w));
    out.append(box);
  }
  out.append(preview(rendered.html), kv([
    ["Words", info.words.toLocaleString()],
    ["Headings", info.headings.length],
    ["Links", info.links.filter(l => !l.image).length + (info.links.some(l => l.image) ? " (+ " + info.links.filter(l => l.image).length + " images)" : "")],
    ["Code blocks", info.codeBlocks.map(c => (c.language ?? "plain") + " (" + c.lines + " lines)").join(", ") || "none"],
    ["Tasks", info.tasksTotal ? info.tasksDone + " of " + info.tasksTotal + " done" : "none"],
    ["Tables", info.tables],
  ]));
  if (info.headings.length) out.append(element("h3", "md-subhead", "Outline"), outline(info));
  tool.setCopy(rendered.html);
});
