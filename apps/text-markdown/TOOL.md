---
id: text-markdown
name: Markdown preview
summary: Safe preview, outline and broken references.
category: text
status: stable
version: 0.2.0
module:
  - name: markdown
    version: 0.2.0
    operations: [analyze, toHtml]
hosts:
  web: /text-markdown/
  cli: toolkit markdown html
inputs:
  - "Markdown text (UTF-8), pasted into the page"
outputs:
  - "HTML fragment shown in a sandboxed preview frame (copy as HTML)"
  - "Outline of headings, undefined references and document statistics"
limits:
  - "4 MiB input (UTF-8)"
  - "16 MiB HTML output"
  - "2,000 entries per analysis list (headings, links, code blocks, undefined references); counts stay exact"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - markdown
  - preview
  - commonmark
  - gfm
  - html
  - outline
  - broken links
  - reference links

description: >-
  Renders Markdown (CommonMark, optionally with the GitHub extensions tables,
  strikethrough, task lists and footnotes) to safe HTML and shows it in a sandboxed
  preview. It also lists the heading outline, word, link, code block, task and table
  counts, and reference links whose definition is missing. Raw HTML in the input is
  either shown as text or removed; unsafe link URLs are blocked.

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

# Markdown preview

Paste Markdown to see it rendered as safe HTML, together with its heading outline and a list of reference links that have no definition (for example `[changelog][missing]`). Use it to check a README or release notes before publishing, or to get an HTML fragment that cannot run scripts.

## Quick start

1. Open `/text-markdown/`. The text box is pre-filled with a sample.
2. Choose how to treat raw HTML and which dialect to use.
3. Click **Render**, then **Copy HTML** to copy the result.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Markdown text | UTF-8 text | yes | At most 4 MiB. **Load sample** restores the sample text. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Raw HTML in the text | Show as text, Remove | Show as text | `escape`: raw HTML appears as visible text; `drop`: it is left out. It is never passed through as HTML. |
| Dialect | GitHub-flavored, CommonMark only | GitHub-flavored | GitHub-flavored enables tables, strikethrough, task lists and footnotes. |

## Output

- Warnings, when present: `Line N: no definition for [label]` for each undefined reference, the number of unsafe links blocked, and the number of raw HTML pieces shown as text or removed.
- The rendered HTML in a sandboxed frame (`sandbox=""`: no scripts, opaque origin).
- A summary: Words, Headings, Links (plus images), Code blocks (language and line count), Tasks (done of total) and Tables.
- An **Outline** of the headings; hovering an entry shows its line number.

**Copy HTML** copies the HTML fragment. There is no download button.

## Usage

### In the browser

1. Paste Markdown into **Markdown text**, or click **Load sample**. The sample contains headings, a task list, a table, a Rust code block, a `<script>` tag, a `javascript:` link and one reference link without a definition.
2. Set **Raw HTML in the text** and **Dialect**.
3. Click **Render**. While it runs, **Cancel** stops the job.
4. Click **Copy HTML** to copy the rendered fragment.

### Command line

```sh
toolkit markdown html [--raw-html escape|drop] [--no-gfm] [-o OUT] <input>
toolkit markdown analyze <input>
```

- `html` renders to an HTML fragment. `--raw-html` defaults to `escape`. `--no-gfm` uses plain CommonMark (no tables, strikethrough, task lists or footnotes). `-o`/`--output` defaults to `-` (stdout); output files are never overwritten.
- When raw HTML was escaped or dropped, or URLs were blocked, a line such as `toolkit: 1 raw HTML piece(s) escaped, 1 unsafe URL(s) blocked` goes to stderr.
- `analyze` prints headings, links, code blocks, tasks, tables, raw HTML count and undefined references as JSON.
- Exit codes: 0 success, 2 usage error, 3 file I/O error, 4 input rejected (over a limit, not UTF-8, or refused by the module), 5 component missing or wrong version, 6 component failure.

### MCP

Not available. The MCP server only offers `markdown_toc` for this module (see the [Table of contents](../markdown-toc/TOOL.md) tool).

## Examples

### Check release notes

Input (the built-in sample, shortened):

```markdown
See the [guide][docs] and the [changelog][missing].

<script>alert('raw HTML is never run')</script>

[A suspicious link](javascript:alert(1))

[docs]: ../
```

With the defaults, the result lists `no definition for [missing]`, `1 unsafe link(s) blocked` and `1 raw HTML piece(s) shown as text`. The `<script>` tag appears as text in the preview and the `javascript:` link points to `#`.

### Render on the command line

```sh
toolkit markdown html --raw-html drop README.md -o README.html
```

## Limits

- Input at most 4 MiB; larger input is rejected with `limit-exceeded` (CLI exit code 4).
- HTML output at most 16 MiB (`limit-exceeded`).
- Analysis lists hold at most 2,000 entries each; the counts stay exact.

## Errors

| Error | Cause | What to do |
|---|---|---|
| `limit-exceeded`: Input is N bytes; maximum is 4194304 bytes | Text larger than 4 MiB | Split the document. |
| `limit-exceeded`: HTML output exceeds 16777216 bytes | Rendered HTML larger than 16 MiB | Render a smaller part. |
| Load / runtime error (module badge) | The WASM module could not be fetched or crashed | Reload the page while connected to the server. |

## Privacy and offline use

Rendering and analysis run in a Web Worker on your device. The server only delivers the page and the WASM module; the tool sends no requests with your text, sets no cookies, uses no analytics and loads nothing from third-party sites. Nothing is stored. The preview frame loads images only from this site or `data:` URLs.

There is no offline cache: the page and module must be fetched from the server. After the module has loaded, rendering keeps working without a network until the page is closed. The CLI runs entirely locally.

## Known limitations

- Link and image URLs must be relative, `#fragment`, `http:`, `https:`, `mailto:` (links only) or `data:image/png|gif|jpeg|webp` (images only). Others, including `javascript:`, `data:text/html` and SVG data URLs, are replaced and counted as blocked.
- Heading attributes (`{#id .class}`) are not supported, and the HTML has no heading ids, so `#anchor` links to headings do not jump within the preview.
- Table column alignment is not rendered.

## See also

- [Table of contents](../markdown-toc/TOOL.md)
- [API reference: markdown](../../docs/API.md#markdown020)
- [CLI exit codes](../../docs/API.md#cli-exit-codes)
