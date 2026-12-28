import { $, createTool, element, jsonText, textSample } from "../shared/ui.js";

const tool = createTool("text");
const text = textSample("sample", "text-input");

tool.onSubmit(async () => {
  const a = await tool.call("analyze", [text(), Number($("top-words").value)]);
  const r = tool.reset();
  const stats = element("div", "stats");
  for (const [label, n] of [["UTF-8 bytes", a.bytes], ["Unicode scalars", a.scalars], ["Graphemes", a.graphemes], ["Words", a.words], ["Lines", a.lines], ["Unique words", a.uniqueWords]]) {
    const card = element("div", "stat");
    card.append(element("span", "", label), element("strong", "", n.toLocaleString()));
    stats.append(card);
  }
  r.append(stats, element("h3", "", "Most frequent words"));
  const freq = element("div", "frequency");
  for (const w of a.topWords) {
    const row = element("div", "frequency-row");
    const bar = element("div", "bar"), fill = element("div");
    fill.style.width = (100 * w.count / a.topWords[0].count) + "%";
    bar.append(fill);
    row.append(element("span", "", w.word), bar, element("strong", "", w.count));
    freq.append(row);
  }
  if (!a.topWords.length) freq.append(element("p", "hint", "No words requested or found."));
  r.append(freq);
  tool.setCopy(jsonText(a));
});
