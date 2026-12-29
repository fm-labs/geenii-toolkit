import { $, createTool, element, filePicker, formatBytes, kv } from "../shared/ui.js";

const tool = createTool("csv");
const picker = filePicker(tool);
const PAGE = 50;
const CELL_CHARS = 200;
const COPY_LIMIT = 4 * 1024 * 1024;
const SAMPLE = "id,name,city,note\n1,Ada Lovelace,London,\"Analyst, Engine\"\n2,Grace Hopper,New York,\"Said \"\"It's easier to ask forgiveness\"\"\"\n"
  + "3,Alan Turing,Wilmslow,\"Two\nlines\"\n4,Katherine Johnson,Hampton,=1+1\n";
// Output format → [delimiter byte, file extension, MIME type].
const CSV_FORMATS = { csv: [44, "csv", "text/csv"], "csv-semicolon": [59, "csv", "text/csv"], tsv: [9, "tsv", "text/tab-separated-values"] };

function showOptions() {
  const out = $("output").value;
  $("json-options").hidden = out !== "json";
  $("csv-options").hidden = !Object.hasOwn(CSV_FORMATS, out);
}
$("output").addEventListener("change", showOptions);
showOptions();
$("sample").addEventListener("click", () => {
  $("delimiter").value = "44";
  picker.set(new File([SAMPLE], "people.csv", { type: "text/csv" }));
});

const readOptions = () => ({
  delimiter: Number($("delimiter").value), quote: 34, hasHeader: $("has-header").checked, flexible: $("flexible").checked,
});
const cell = value => value.length > CELL_CHARS ? value.slice(0, CELL_CHARS) + "…" : value;
const stem = name => name.replace(/\.[^.]*$/, "") || "table";

function table(page, columns) {
  const t = element("table", "match-table csv-table");
  const head = t.createTHead().insertRow();
  head.append(element("th", "csv-index", "#"));
  for (let i = 0; i < columns; i++) head.append(element("th", "", page.headers[i] ?? "Column " + (i + 1)));
  const body = t.createTBody();
  for (const row of page.rows) {
    const tr = body.insertRow();
    tr.title = "Line " + row.line;
    tr.append(element("td", "csv-index", row.index + 1));
    for (let i = 0; i < columns; i++) {
      const td = element("td", "", cell(row.fields[i] ?? ""));
      if (i >= row.fields.length) td.className = "csv-missing";
      tr.append(td);
    }
    // Extra fields of a (flexible) longer row.
    for (const extra of row.fields.slice(columns)) tr.append(element("td", "csv-extra", cell(extra)));
  }
  return t;
}

/** Paginated table that re-queries the guest for each page (bytes are kept, never transferred). */
function pager(bytes, options, columns, first) {
  const box = element("div", "csv-preview");
  const status = element("span", "csv-page");
  const prev = element("button", "link-button", "← Previous"), next = element("button", "link-button", "Next →");
  prev.type = next.type = "button";
  const nav = element("div", "csv-pager");
  nav.append(prev, status, next);
  const scroll = element("div", "csv-scroll");
  box.append(nav, scroll);
  const show = page => {
    scroll.replaceChildren(table(page, columns));
    const end = page.start + page.rows.length;
    status.textContent = page.total ? "Rows " + (page.start + 1).toLocaleString("en") + "–" + end.toLocaleString("en") + " of " + page.total.toLocaleString("en") : "No data rows";
    prev.disabled = page.start === 0;
    next.disabled = end >= page.total;
    prev.onclick = () => go(Math.max(0, page.start - PAGE));
    next.onclick = () => go(page.start + PAGE);
  };
  const go = async start => {
    prev.disabled = next.disabled = true;
    try { show(await tool.call("preview", [bytes, options, start, PAGE])); }
    catch (e) { tool.fail(e); }
  };
  show(first);
  return box;
}

function download(blob, name) {
  const link = element("a", "download", "Download " + name);
  link.href = tool.objectURL(blob);
  link.download = name;
  return link;
}

tool.onSubmit(async () => {
  const bytes = await picker.bytes(), name = picker.name, options = readOptions(), out = $("output").value;
  const info = await tool.call("inspect", [bytes, options]);
  const page = await tool.call("preview", [bytes, options, 0, PAGE]);
  let converted;
  if (out === "json") {
    const text = await tool.call("toJson", [bytes, options, { pretty: $("pretty").checked, headerNames: $("rename-headers").checked ? "rename" : "reject" }]);
    converted = { blob: new Blob([text], { type: "application/json" }), file: stem(name) + ".json", text };
  } else if (Object.hasOwn(CSV_FORMATS, out)) {
    const [delimiter, ext, type] = CSV_FORMATS[out];
    const data = await tool.call("convert", [bytes, options, {
      delimiter, quoteStyle: $("always-quote").checked ? "always" : "necessary", lineEnding: $("crlf").checked ? "crlf" : "lf",
      formulaSafe: $("formula-safe").checked, writeBom: $("bom").checked,
    }]);
    const suffix = ext === "csv" && name.toLowerCase().endsWith(".csv") ? "-converted.csv" : "." + ext;
    converted = { blob: new Blob([data], { type }), file: stem(name) + suffix, size: data.byteLength };
  }

  const r = tool.reset();
  r.append(kv([
    ["File", name],
    ["Rows", info.rows.toLocaleString("en") + (options.hasHeader ? " + header" : "")],
    ["Columns", info.columns === info.minColumns ? info.columns : info.minColumns + "–" + info.columns],
    ["Byte order mark", info.bom ? "yes (skipped)" : "no"],
  ]));
  if (info.warnings.length) {
    const list = element("ul", "md-warnings csv-warnings");
    for (const w of info.warnings) list.append(element("li", "", w));
    r.append(list);
  }
  r.append(pager(bytes, options, Math.max(info.columns, info.headers.length), page));
  if (converted) {
    const size = converted.text !== undefined ? converted.blob.size : converted.size;
    r.append(element("p", "hint", converted.file + " · " + formatBytes(size)), download(converted.blob, converted.file));
    if (converted.text !== undefined && converted.text.length <= COPY_LIMIT) tool.setCopy(converted.text);
  }
});
