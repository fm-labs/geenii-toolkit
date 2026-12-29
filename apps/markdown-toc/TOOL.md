---
id: markdown-toc
name: Table of contents
summary: Nested heading links for a Markdown page.
category: text
status: stable
version: 0.2.0
module:
  - name: markdown
    version: 0.2.0
    operations: [toc]
hosts:
  web: /markdown-toc/
  cli: toolkit markdown toc
  mcp: [markdown_toc]
inputs:
  - "Markdown text (UTF-8), pasted into the page"
outputs:
  - "Nested Markdown list of [text](#anchor) links (copy as Markdown)"
  - "Entries with level, text, anchor, line, depth and parent (CLI --json, MCP)"
limits:
  - "4 MiB input (UTF-8)"
  - "2,000 entries; the rest are left out"
  - "16 MiB table of contents output"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - markdown
  - table of contents
  - toc
  - headings
  - anchors
  - github
  - slug

description: >-
  Builds a table of contents from the headings of a Markdown page: a nested list of
  links with GitHub-style anchors, ready to paste into the document. You choose the
  shallowest and deepest heading level to include. Headings inside code blocks are
  ignored, and repeated headings get -1, -2 suffixes as on GitHub.

offline:
  supported: false
  notes: >-
    The page and its WASM module are fetched from the server on first use. Once the
    module is loaded it keeps working without a network until the page is closed, but
    reloading needs the server. There is no service worker or offline cache.

on-device-only: true
privacy:
  network-requests: none
  data-stored: none
---

# Table of contents

Turns the headings of a Markdown document into a nested list of `[text](#anchor)` links. The anchors follow GitHub's rules, so the list works in READMEs and other pages rendered by GitHub or renderers that use the same slug rule.

## Quick start

1. Open `/markdown-toc/`. The text box is pre-filled with a sample.
2. Pick **From heading level** and **To heading level**.
3. Click **Build contents**, then **Copy Markdown** and paste the list into your document.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Markdown text | UTF-8 text | yes | At most 4 MiB. **Load sample** restores the sample text. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| From heading level | H1–H6 | H1 | Shallowest heading level included. |
| To heading level | H1–H6 | H3 | Deepest heading level included. Must not be above "From". |

The CLI and MCP tool default to levels 1 to 6.

## Output

- A tree of the entries, each with its text and `#anchor`; hovering shows the line number and level. An empty heading is shown as "(empty heading)".
- The **Markdown** list: two spaces of indent per depth, ASCII punctuation in the text backslash-escaped.
- A summary with the number of entries and the levels found.

**Copy Markdown** copies the list. There is no download button. If there are no headings in the chosen range, the result says `No headings between H1 and H3.` (with the chosen levels).

## Usage

### In the browser

1. Paste Markdown into **Markdown text**, or click **Load sample**. The sample has nested headings, a repeated `## Usage`, a Setext heading, a heading inside a code block and `## Grüße & FAQ?`.
2. Choose the level range.
3. Click **Build contents**. While it runs, **Cancel** stops the job.
4. Click **Copy Markdown**.

### Command line

```sh
toolkit markdown toc [--min-level N] [--max-level N] [--json] [-o OUT] <input>
```

- `--min-level`, `--max-level`: 1–6, defaults 1 and 6.
- `--json` prints the entries (`level`, `text`, `anchor`, `line`, `depth`, `parent`) and `truncated` as JSON instead of the Markdown list.
- `-o`/`--output` defaults to `-` (stdout); output files are never overwritten.
- With more than 2,000 headings, `toolkit: more than 2000 headings; the rest are left out` goes to stderr.
- Exit codes: 0 success, 2 usage error, 3 file I/O error, 4 input rejected, 5 component missing or wrong version, 6 component failure.

### MCP

Tool `markdown_toc` (read-only). Arguments: `markdown` (at most 4 MiB), `minLevel` and `maxLevel` (1–6, defaults 1 and 6). Result (`structuredContent`): `{entries[{level, text, anchor, line, depth, parent}], markdown, truncated}`; `parent` is `null` for top-level entries. The text content is the Markdown list, or `No headings in the selected range.`

```json
{ "name": "markdown_toc", "arguments": { "markdown": "# Title\n\n## Install\n", "maxLevel": 3 } }
```

## Examples

### The built-in sample, H1 to H3

```sh
toolkit markdown toc --max-level 3 sample.md
```

```markdown
- [Toolkit guide](#toolkit-guide)
  - [Install](#install)
    - [With Docker](#with-docker)
    - [From source](#from-source)
  - [Usage](#usage)
    - [Command line](#command-line)
  - [Usage](#usage-1)
  - [Setext heading](#setext-heading)
  - [Grüße \& FAQ\?](#grüße--faq)
```

The H4 `Exit codes` is outside the range and left out, the heading in the code block is ignored, and the second `Usage` gets `-1`.

## Limits

- Input at most 4 MiB (`limit-exceeded`).
- At most 2,000 entries; the result is marked truncated and the page shows "Only the first 2,000 headings are listed."
- The Markdown list may be at most 16 MiB (`limit-exceeded`).

## Errors

| Error | Cause | What to do |
|---|---|---|
| “From” level must not be deeper than “To” level. | From level is above To level (page check) | Pick a From level at or above the To level. |
| `invalid-input`: Heading levels must be between 1 and 6, minimum not above maximum | Same, from CLI or MCP | Fix `--min-level`/`--max-level` or `minLevel`/`maxLevel`. |
| `limit-exceeded`: Input is N bytes; maximum is 4194304 bytes | Text larger than 4 MiB | Split the document. |
| `limit-exceeded`: Table of contents exceeds 16777216 bytes | Output too large | Narrow the level range. |

## Privacy and offline use

The table of contents is built in a Web Worker on your device. The server only delivers the page and the WASM module; the tool sends no requests with your text, sets no cookies, uses no analytics and loads nothing from third-party sites. Nothing is stored.

There is no offline cache: the page and module must be fetched from the server. After the module has loaded, it keeps working without a network until the page is closed. The CLI and the MCP server (a proof of concept) also run locally.

## Known limitations

- Every heading reserves its anchor, also those outside the level range, so anchors match the page on GitHub.
- Skipped levels nest directly (an H4 under an H2).
- Entry text is plain text: emphasis, links and inline code are flattened; images and raw HTML are left out.
- The [Markdown preview](../text-markdown/TOOL.md) does not add heading ids, so these anchors are for pages rendered elsewhere.

## See also

- [Markdown preview](../text-markdown/TOOL.md)
- [API reference: markdown](../../docs/API.md#markdown020)
- [MCP server](../../docs/MCP.md)
- [CLI exit codes](../../docs/API.md#cli-exit-codes)
