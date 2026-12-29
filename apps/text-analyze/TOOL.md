---
id: text-analyze
name: Analyze text
summary: Unicode-aware counts and word frequency.
category: text
status: stable
version: 0.2.0
module:
  - name: text
    version: 0.2.0
    operations: [analyze]
hosts:
  web: /text-analyze/
  cli: toolkit text analyze
  mcp: [text_analyze]
inputs:
  - "UTF-8 text, pasted into a text field"
outputs:
  - "JSON statistics: bytes, scalars, graphemes, words, lines, uniqueWords, topWords"
limits:
  - "4 MiB UTF-8 input"
  - "top words: 0 to 100"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - word count
  - character count
  - grapheme
  - unicode
  - word frequency
  - line count

description: >-
  Counts UTF-8 bytes, Unicode scalar values, grapheme clusters, words, lines and
  unique words in a text, and lists the most frequent words. Useful for checking
  length limits where "characters" can mean different things, or for a quick look
  at word usage. The only option is how many top words to list (0 to 100).

offline:
  supported: false
  notes: >-
    The page and its WASM module are fetched from the server on first use. Once the
    module is loaded it keeps working without a network until the page is closed,
    but reloading the page needs the server.

on-device-only: true
privacy:
  network-requests: "None with your data. The page and the text module are loaded from the same server; nothing is loaded from third-party sites."
  data-stored: none
---

# Analyze text

Analyze text counts a text in several Unicode-aware ways at once: UTF-8 bytes, Unicode scalar values, grapheme clusters (what a reader sees as one character, including combined emoji), words, lines and unique words. It also lists the most frequent words with a bar chart. Use it when "length" matters and you need to know which kind of length.

## Quick start

1. Open `/text-analyze/`. A sample text is already in the **Text** field.
2. Paste your own text, and set **Top words** if you want more or fewer than 10.
3. Click **Analyze text**, then **Copy JSON** to copy the full result.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Text | UTF-8 text | yes | Up to 4 MiB. Empty input is allowed. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Top words | integer 0–100 | 10 | Number of most frequent words to list. 0 lists none. |

## Output

- Six counters: **UTF-8 bytes**, **Unicode scalars**, **Graphemes**, **Words**, **Lines**, **Unique words**.
- **Most frequent words**: each word with its count and a bar relative to the most frequent one. If none were requested or found, the page shows "No words requested or found."
- **Copy JSON** copies the result as `{bytes, scalars, graphemes, words, lines, uniqueWords, topWords: [{word, count}]}`.

How things are counted (docs/API.md):

- Words use Unicode word segmentation; punctuation-only tokens are not words.
- Lines follow Rust `str.lines`: CRLF and LF both end a line, empty input has 0 lines, and a final line break does not add an empty line.
- Unique words and the top-word list use NFC-normalized, lowercased words, so `Café` and `café` count as one word. Other counts use the original input.
- Top words are sorted by count (descending), then by word (ascending).

## Usage

### In the browser

1. Paste text into **Text**. **Load sample** restores the sample text.
2. Set **Top words** (0–100).
3. Click **Analyze text**. The module loads on the first run; the badge in the header shows its state.
4. While it runs, **Cancel** stops the job (the worker is terminated).
5. Click **Copy JSON** to copy the result.

### Command line

```sh
toolkit text analyze [--top <n>] <input>
```

- `<input>`: a UTF-8 file, or `-` for stdin. At most 4 MiB.
- `--top <n>`: number of top words, default 10. Values over 100 are rejected (exit 4).
- Prints the result as JSON on stdout.
- Exit codes: 0 success, 2 usage error, 3 file I/O error, 4 input rejected (over 4 MiB, not UTF-8, or refused by the module), 5 component missing, 6 component failure.

### MCP

The local MCP server (proof of concept, docs/MCP.md) offers `text_analyze`. Arguments: `text` (at most 4 MiB UTF-8) and `top` 0–100 (default 10). The structured result has the same fields as the browser's JSON.

```json
{ "name": "text_analyze", "arguments": { "text": "Café café. Hello!", "top": 3 } }
```

## Examples

### Sample text

Input (the page's sample):

```text
Rust makes portable tools possible. Portable tools work in the browser and the terminal.

Café café. Hello, 世界! 👩‍💻
```

With **Top words** 10, the result is: 129 UTF-8 bytes, 115 Unicode scalars, 113 graphemes, 19 words, 3 lines, 15 unique words. The top words start with `café`, `portable`, `the` and `tools` (2 each); the rest occur once.

### Command line

```sh
toolkit text analyze --top 3 notes.txt
```

Prints JSON with `topWords` limited to three entries.

## Limits

- Input: 4 MiB of UTF-8. Larger input is rejected before the module runs (browser: "Input exceeds module byte limit"; CLI: "input exceeds 4194304 bytes", exit 4).
- Top words: 0 to 100.
- Browser jobs time out after 60 seconds; the worker is then terminated.

## Errors

| Error | Cause | What to do |
|---|---|---|
| `Input exceeds module byte limit (N > 4194304 bytes)` | Text is over 4 MiB (checked in the page). | Analyze a shorter text. |
| `limit-exceeded`: `Input is N bytes; maximum is 4194304 bytes` | Text is over 4 MiB (checked by the module). | Analyze a shorter text. |
| `invalid-input`: `top must be between 0 and 100` | Top words over 100 (CLI or MCP). | Use a value from 0 to 100. |
| `input must be valid UTF-8 (invalid byte at N)` | CLI input file is not UTF-8. | Convert it first, e.g. with [Convert encoding](../encoding-convert/TOOL.md). |
| `Operation cancelled` | **Cancel** was clicked. | Run again. |
| `Operation timed out; worker terminated` | The job took over 60 seconds. | Try a smaller input. |

## Privacy and offline use

The text is processed in a Web Worker on your device by the text WASM module. The server only delivers static files; the tool sends no requests with your data, uses no cookies or analytics, and loads nothing from third-party sites. Nothing is stored.

There is no offline cache. The page and module are fetched on first use; after that the tool keeps working without a network until the page is closed, but reloading needs the server. The CLI and MCP hosts also run locally.

## Known limitations

- No stemming and no language-specific word segmentation: `tool` and `tools` are different words.
- Lowercasing is not full Unicode case folding.
- Word and grapheme rules follow Unicode defaults; results for some scripts may differ from what a native reader expects.

## See also

- [Normalize text](../text-normalize/TOOL.md)
- [Compare text](../text-diff/TOOL.md)
- [Find & replace](../text-regex/TOOL.md)
- [API reference: text@0.2.0](../../docs/API.md#text020)
- [MCP server](../../docs/MCP.md)
