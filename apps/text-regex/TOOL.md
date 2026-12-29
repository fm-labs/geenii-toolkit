---
id: text-regex
name: Find & replace
summary: Regular expressions with highlighted matches.
category: text
status: stable
version: 0.1.0
module:
  - name: regex
    version: 0.1.0
    operations: [find, replace]
hosts:
  web: /text-regex/
  cli: toolkit regex find
inputs:
  - "UTF-8 text, pasted into a text field"
  - "Regular expression in Rust regex syntax"
outputs:
  - "Highlighted matches and a table of matches with capture groups (JSON)"
  - "Text with all matches replaced"
limits:
  - "4 MiB input text"
  - "8 KiB pattern, at most 64 groups"
  - "64 KiB replacement string"
  - "16 MiB result text"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - regex
  - regular expression
  - find
  - replace
  - search
  - capture groups
  - pattern

description: >-
  Searches a text with a regular expression, highlights every match and lists
  its byte range and capture groups, or replaces all matches. Replacements can
  refer to groups with $1 or ${name}, or be inserted literally. Uses Rust regex
  syntax, which runs in linear time: no look-around or backreferences, but a
  pattern can never make matching hang.

offline:
  supported: false
  notes: >-
    The page and its WASM module are fetched from the server on first use. Once the
    module is loaded it keeps working without a network until the page is closed,
    but reloading the page needs the server.

on-device-only: true
privacy:
  network-requests: "None with your data. The page and the regex module are loaded from the same server; nothing is loaded from third-party sites."
  data-stored: none
---

# Find & replace

Find & replace runs a regular expression over a text. In **Find** mode it highlights each match in the text and shows a table with byte ranges, matched text and capture groups. In **Replace all** mode it replaces every match and shows the new text.

## Quick start

1. Open `/text-regex/`. A sample text, pattern and replacement are already filled in.
2. Choose **Action**: **Find** or **Replace all**.
3. Click **Run**, then **Copy**.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Text | UTF-8 text | yes | Up to 4 MiB. |
| Pattern | Rust regex syntax | yes | Up to 8 KiB, at most 64 groups. Inline flags such as `(?i)` work. |
| Replace with | text | only for Replace all | Up to 64 KiB. `$1`, `${name}` and `$$` are expanded unless inserted literally. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Ignore case | on/off | off | Case-insensitive matching. |
| ^ $ match at each line | on/off | off | `^` and `$` match at line boundaries, not only at the start and end of the text. |
| . matches newline | on/off | off | `.` also matches `\n`. |
| Action | Find, Replace all | Find | Search only, or replace every match. |
| Insert the replacement literally ($ has no meaning) | on/off | off | Replacement is inserted as is, without group references. |

Fixed in the web app: Find lists at most 2,000 matches; Replace all replaces every match.

## Output

- **Find**: a verdict (`n match(es)`, with ", first n shown" when more than 2,000 were found, or "No match"), the text with matches highlighted (empty matches are marked separately), and a table with **#**, **Byte range**, **Match** and, if the pattern has groups, **Groups** (`name=text` or `number=text`). The table shows the first 200 matches.
- **Replace all**: `n replacement(s)` and the resulting text.
- **Copy** copies the JSON match list (`{matches, total, truncated, groups}`) in Find mode, or the replaced text in Replace mode. There is no file download.

## Usage

### In the browser

1. Paste the text and enter a pattern. **Load sample** restores the sample.
2. Set the flags, choose **Action**, and for **Replace all** fill in **Replace with**.
3. Click **Run**. The module loads on the first run.
4. While it runs, **Cancel** stops the job (the worker is terminated).
5. Click **Copy**.

### Command line

```sh
toolkit regex find -p <pattern> [-i] [-m] [-s] [--max-matches <n>] <input>
toolkit regex replace -p <pattern> -r <replacement> [-i] [-m] [-s] [--literal] [--max-replacements <n>] [-o <file>] <input>
```

- `<input>`: a UTF-8 file, or `-` for stdin. At most 4 MiB.
- `-p, --pattern`; `-i, --ignore-case`; `-m, --multi-line`; `-s, --dot-all`.
- `find` prints matches as JSON (UTF-8 byte offsets). `--max-matches` 1–10000, default 100; `total` still counts all matches.
- `replace` writes the text to `-o, --output` (default `-`, stdout; an existing file is never overwritten) and prints `toolkit: n replacement(s)` on stderr. `--literal` inserts the replacement as is; `--max-replacements` limits replacements (0 = all, the default).
- Exit codes: 0 success, 1 `find` found nothing, 2 usage error, 3 file I/O error, 4 input rejected (including pattern syntax errors), 5 component missing, 6 component failure.

### MCP

Not available.

## Examples

### Reformat dates (the sample)

Text:

```text
Grüße aus Köln, 2026-12-29.
Release 2027-01-02 ✓
No date here 👩‍💻
```

Pattern `(?P<year>\d{4})-(\d{2})-(\d{2})`. **Find** reports 2 matches, `2026-12-29` at bytes 19–29 and `2027-01-02` at bytes 39–49, with 3 groups. **Replace all** with `$3.$2.${year}` gives:

```text
Grüße aus Köln, 29.12.2026.
Release 02.01.2027 ✓
No date here 👩‍💻
```

Command line:

```sh
toolkit regex replace -p '(?P<year>\d{4})-(\d{2})-(\d{2})' -r '$3.$2.${year}' dates.txt
```

## Limits

- Input text: 4 MiB. Pattern: 8 KiB. Replacement: 64 KiB.
- At most 64 groups and nesting depth 100; the compiled pattern may use at most 2 MiB (lazy-DFA cache 4 MiB).
- Matched text returned by Find, and the result of Replace, at most 16 MiB each.
- Matches listed: 1–10,000 (web app: 2,000; CLI default: 100).
- Browser jobs time out after 60 seconds; the worker is then terminated.

## Errors

| Error | Cause | What to do |
|---|---|---|
| `Enter a pattern.` | Pattern field is empty (web app). | Enter a pattern. |
| `invalid-input`: `Invalid pattern: regex parse error: …` | Syntax error; the message points at the problem with a caret. | Fix the pattern. Look-around and backreferences are not supported. |
| `limit-exceeded`: `Pattern is longer than 8192 bytes` | Pattern over 8 KiB. | Shorten the pattern. |
| `limit-exceeded`: `Pattern has N groups; maximum is 64` | Too many groups. | Use non-capturing groups `(?:…)`. |
| `limit-exceeded`: `Pattern compiles to more than N bytes; simplify it` | Pattern too large once compiled, e.g. `\w{1000}{1000}`. | Simplify the pattern. |
| `limit-exceeded`: `Matched text exceeds 16777216 bytes; lower max-matches or use fewer groups` | Find result too large. | Lower the match count or use fewer groups. |
| `limit-exceeded`: `Result exceeds 16777216 bytes` | Replaced text too large. | Use a shorter replacement or smaller input. |
| `limit-exceeded`: `Replacement is longer than 65536 bytes` | Replacement over 64 KiB. | Shorten it. |
| `Operation cancelled` / `Operation timed out; worker terminated` | **Cancel** clicked, or the job took over 60 seconds. | Run again, or use a smaller input. |

## Privacy and offline use

The text and pattern are processed in a Web Worker on your device by the regex WASM module. The server only delivers static files; the tool sends no requests with your data, uses no cookies or analytics, and loads nothing from third-party sites. Nothing is stored.

There is no offline cache. The page and module are fetched on first use; after that the tool keeps working without a network until the page is closed, but reloading needs the server. The CLI also runs locally.

## Known limitations

- No look-around and no backreferences (Rust `regex` syntax).
- `\w`, `\d`, `\s` and `\b` are Unicode-aware, but POSIX classes such as `[[:alpha:]]` are ASCII-only; use `\p{L}` for all letters.
- In a replacement, `$1a` means the group named `1a`; write `${1}a`.
- Byte ranges are UTF-8 byte offsets, not character positions.
- The web app has no "replace first n" option; the CLI has `--max-replacements`.

## See also

- [Compare text](../text-diff/TOOL.md)
- [Analyze text](../text-analyze/TOOL.md)
- [Normalize text](../text-normalize/TOOL.md)
- [API reference: regex@0.1.0](../../docs/API.md#regex010)
- [CLI exit codes](../../docs/API.md#cli-exit-codes)
