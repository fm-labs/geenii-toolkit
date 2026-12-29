import { $, createTool, element, kv } from "../shared/ui.js";

const tool = createTool("markdown");

function loadSample() {
  $("text-input").value = [
    "# Toolkit guide", "",
    "## Install", "", "### With Docker", "", "### From source", "",
    "## Usage", "", "### Command line", "", "#### Exit codes", "",
    "## Usage", "", "Repeated headings get unique anchors.", "",
    "Setext heading", "--------------", "",
    "```md", "# Not a heading: inside a code block", "```", "",
    "## Grüße & FAQ?", "",
  ].join("\n");
}
$("sample").addEventListener("click", loadSample);
loadSample();

/** Nested lists from the flat entries (each parent comes before its children). */
function tree(entries) {
  const root = element("ul", "toc-tree");
  const children = new Map();
  entries.forEach((e, i) => {
    const li = element("li");
    const label = element("span", "toc-text", e.text || "(empty heading)");
    label.title = "Line " + e.line + " · H" + e.level;
    li.append(label, element("span", "toc-anchor mono", "#" + e.anchor));
    const parent = e.parent === undefined ? root : children.get(e.parent);
    parent.append(li);
    const sub = element("ul");
    li.append(sub);
    children.set(i, sub);
  });
  for (const ul of children.values()) if (!ul.childElementCount) ul.remove();
  return root;
}

tool.onSubmit(async () => {
  const minLevel = Number($("min-level").value), maxLevel = Number($("max-level").value);
  if (minLevel > maxLevel) throw new Error("“From” level must not be deeper than “To” level.");
  const t = await tool.call("toc", [$("text-input").value, { minLevel, maxLevel }]);
  const out = tool.reset();
  if (!t.entries.length) {
    out.append(element("div", "empty", "No headings between H" + minLevel + " and H" + maxLevel + "."));
    return;
  }
  if (t.truncated) {
    const box = element("ul", "md-warnings");
    box.append(element("li", "", "Only the first 2,000 headings are listed."));
    out.append(box);
  }
  out.append(tree(t.entries), element("h3", "md-subhead", "Markdown"), element("pre", "toc-markdown", t.markdown), kv([
    ["Entries", t.entries.length],
    ["Levels", "H" + Math.min(...t.entries.map(e => e.level)) + "–H" + Math.max(...t.entries.map(e => e.level))],
  ]));
  tool.setCopy(t.markdown);
});
