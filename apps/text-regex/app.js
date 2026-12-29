import { $, createTool, element, jsonText } from "../shared/ui.js";
import { utf8Slicer } from "../shared/text.js";

const tool = createTool("regex");
const MAX_MATCHES = 2000;
const TABLE_ROWS = 200;

function loadSample() {
  $("text-input").value = "Grüße aus Köln, 2026-12-29.\nRelease 2027-01-02 ✓\nNo date here 👩‍💻\n";
  $("pattern").value = "(?P<year>\\d{4})-(\\d{2})-(\\d{2})";
  $("replacement").value = "$3.$2.${year}";
}
$("sample").addEventListener("click", loadSample);
loadSample();

const flags = () => ({
  caseInsensitive: $("case-insensitive").checked,
  multiLine: $("multi-line").checked,
  dotMatchesNewLine: $("dot-all").checked,
});

/** The input with every match wrapped in <mark>, built from UTF-8 byte offsets. */
function highlight(input, matches) {
  const slice = utf8Slicer(input);
  const pre = element("pre", "regex-hl");
  let at = 0;
  matches.forEach((m, i) => {
    pre.append(document.createTextNode(slice(at, m.start)));
    const mark = element("mark", "", slice(m.start, m.end));
    mark.title = "Match " + (i + 1);
    if (m.start === m.end) mark.className = "empty-match";
    pre.append(mark);
    at = m.end;
  });
  pre.append(document.createTextNode(slice(at, new TextEncoder().encode(input).length)));
  return pre;
}

function matchTable(matches, groups) {
  const table = element("table", "match-table");
  const head = element("tr");
  head.append(element("th", "", "#"), element("th", "", "Byte range"), element("th", "", "Match"));
  if (groups) head.append(element("th", "", "Groups"));
  table.append(head);
  matches.slice(0, TABLE_ROWS).forEach((m, i) => {
    const tr = element("tr");
    tr.append(element("td", "", i + 1), element("td", "mono", m.start + "–" + m.end), element("td", "mono", m.text));
    if (groups) tr.append(element("td", "mono", m.captures.map(c => (c.name ?? c.group) + "=" + c.text).join("  ")));
    table.append(tr);
  });
  return table;
}

tool.onSubmit(async () => {
  const input = $("text-input").value, pattern = $("pattern").value;
  if (!pattern) throw new Error("Enter a pattern.");
  if ($("mode").value === "replace") {
    const options = { mode: $("literal").checked ? "literal" : "expand", maxReplacements: 0 };
    const r = await tool.call("replace", [input, pattern, flags(), $("replacement").value, options]);
    const out = tool.reset();
    out.append(element("div", "verdict " + (r.replacements ? "match" : "mismatch"), r.replacements + " replacement(s)"),
      element("pre", "regex-output", r.text));
    tool.setCopy(r.text);
    return;
  }
  const r = await tool.call("find", [input, pattern, flags(), MAX_MATCHES]);
  const out = tool.reset();
  out.append(element("div", "verdict " + (r.total ? "match" : "mismatch"),
    r.total ? r.total + " match(es)" + (r.truncated ? ", first " + r.matches.length + " shown" : "") : "No match"));
  if (r.total) out.append(highlight(input, r.matches), matchTable(r.matches, r.groups));
  if (r.matches.length > TABLE_ROWS) out.append(element("p", "hint", "Table shows the first " + TABLE_ROWS + " matches."));
  tool.setCopy(jsonText(r));
});
