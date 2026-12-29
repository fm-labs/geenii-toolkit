import { $, createTool, element, kv, jsonText } from "../shared/ui.js";
import { utf8Slicer } from "../shared/text.js";

const tool = createTool("diff");
const SAMPLE_OLD = "Grüße aus Köln\nThe quick brown fox\njumps over the lazy dog.\nLine four\nLine five\n";
const SAMPLE_NEW = "Grüße aus Köln\nThe quick red fox\njumps over the lazy dog.\nLine five\nLine six 🦊\n";
const MAX_ROWS = 2000;     // rendered rows; the component also caps runs
const KEEP = 3;            // unchanged lines kept around a change

function loadSample() { $("old-text").value = SAMPLE_OLD; $("new-text").value = SAMPLE_NEW; }
$("sample").addEventListener("click", loadSample);
loadSample();

const splitLines = s => s.match(/[^\n]*\n|[^\n]+$/g) ?? [];

function row(kind, oldNo, newNo, text) {
  const r = element("div", "diff-row " + kind);
  const code = element("span", "code", text.replace(/\r?\n$/, ""));
  if (!text.endsWith("\n")) code.append(element("span", "nonl", "no newline at end"));
  r.append(element("span", "ln", oldNo ?? ""), element("span", "ln", newNo ?? ""),
    element("span", "sign", kind === "ins" ? "+" : kind === "del" ? "−" : " "), code);
  return r;
}

function renderLines(result, oldText, newText) {
  const oldSlice = utf8Slicer(oldText), newSlice = utf8Slicer(newText);
  const box = element("div", "diff-lines");
  let rows = 0;
  const add = r => { if (rows++ < MAX_ROWS) box.append(r); };
  result.runs.forEach((run, i) => {
    if (run.kind === "equal") {
      const lines = splitLines(oldSlice(run.oldStart, run.oldEnd));
      const head = i === 0 ? 0 : KEEP, tail = i === result.runs.length - 1 ? 0 : KEEP;
      lines.forEach((line, j) => {
        if (lines.length > head + tail + 1 && j >= head && j < lines.length - tail) {
          if (j === head) add(element("div", "diff-row skip", "… " + (lines.length - head - tail) + " unchanged lines …"));
          return;
        }
        add(row("eq", run.oldToken + j + 1, run.newToken + j + 1, line));
      });
    } else if (run.kind === "delete") {
      splitLines(oldSlice(run.oldStart, run.oldEnd)).forEach((line, j) => add(row("del", run.oldToken + j + 1, null, line)));
    } else {
      splitLines(newSlice(run.newStart, run.newEnd)).forEach((line, j) => add(row("ins", null, run.newToken + j + 1, line)));
    }
  });
  return box;
}

function renderWords(result, oldText, newText) {
  const oldSlice = utf8Slicer(oldText), newSlice = utf8Slicer(newText);
  const pre = element("pre", "diff-inline");
  for (const run of result.runs) {
    if (run.kind === "equal") pre.append(document.createTextNode(newSlice(run.newStart, run.newEnd)));
    else if (run.kind === "delete") pre.append(element("del", "", oldSlice(run.oldStart, run.oldEnd)));
    else pre.append(element("ins", "", newSlice(run.newStart, run.newEnd)));
  }
  return pre;
}

tool.onSubmit(async () => {
  const oldText = $("old-text").value, newText = $("new-text").value;
  const view = $("view").value, algorithm = $("algorithm").value, ignoreCr = $("ignore-cr").checked;

  if (view === "unified") {
    const patch = await tool.call("unified", [oldText, newText, { algorithm, ignoreCr, context: 3, oldLabel: "original", newLabel: "changed" }]);
    const r = tool.reset();
    if (!patch) { r.append(element("div", "verdict match", "The texts are identical.")); return; }
    const link = element("a", "download", "Download .patch");
    link.href = tool.objectURL(new Blob([patch], { type: "text/x-diff" }));
    link.download = "changes.patch";
    r.append(element("pre", "diff-patch", patch), link);
    tool.setCopy(patch);
    return;
  }

  const result = await tool.call("compare", [oldText, newText, { granularity: view, algorithm, ignoreCr, maxRuns: 10_000 }]);
  const r = tool.reset();
  const { equal, inserted, deleted } = result.stats;
  const unit = view === "line" ? "lines" : "words and spaces";
  r.append(element("div", "verdict " + (result.identical ? "match" : "mismatch"),
    result.identical ? "The texts are identical." : "+" + inserted + " / −" + deleted + " " + unit + " (" + equal + " unchanged)"));
  if (!result.identical) r.append(view === "line" ? renderLines(result, oldText, newText) : renderWords(result, oldText, newText));
  if (result.truncated) r.append(element("p", "hint", "Only the first " + result.runs.length + " changes are shown."));
  r.append(kv([["Original", result.oldTokens + " " + unit], ["Changed", result.newTokens + " " + unit]]));
  tool.setCopy(jsonText(result));
});
