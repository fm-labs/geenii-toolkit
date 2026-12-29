---
id: text-diff
name: Compare text
summary: Line and word differences, unified diffs.
category: text
status: stable
version: 0.1.0
module:
  - name: diff
    version: 0.1.0
    operations: [compare, unified]
hosts:
  web: /text-diff/
  cli: toolkit diff compare
inputs:
  - "Two UTF-8 texts (original and changed), pasted into text fields"
outputs:
  - "Changed lines or words, highlighted"
  - "Unified diff (changes.patch)"
  - "JSON list of equal/insert/delete runs with UTF-8 byte offsets"
limits:
  - "4 MiB for both texts together"
  - "200,000 lines or words per text"
  - "16 MiB unified diff output"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - diff
  - compare
  - unified diff
  - patch
  - changes
  - myers
  - patience
  - histogram

description: >-
  Compares two texts and shows what changed, line by line or word by word, or
  produces a unified diff that applies with patch. You can choose the diff
  algorithm (Myers, Patience or Histogram) and treat Windows (CRLF) and Unix (LF)
  line ends as equal.

offline:
  supported: false
  notes: >-
    The page and its WASM module are fetched from the server on first use. Once the
    module is loaded it keeps working without a network until the page is closed,
    but reloading the page needs the server.

on-device-only: true
privacy:
  network-requests: "None with your data. The page and the diff module are loaded from the same server; nothing is loaded from third-party sites."
  data-stored: none
---

# Compare text

Compare text shows the differences between an original and a changed text. It can list changed lines with line numbers, mark changed words inline, or produce a unified diff (`diff -u` format) that you can save as a `.patch` file and apply with `patch`.

## Quick start

1. Open `/text-diff/`. Sample texts are already in **Original** and **Changed**.
2. Paste your texts and choose what to **Show**.
3. Click **Compare**, then **Copy** (or **Download .patch** for a unified diff).

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Original | UTF-8 text | yes | Together with Changed at most 4 MiB. May be empty. |
| Changed | UTF-8 text | yes | Together with Original at most 4 MiB. May be empty. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Show | Changed lines, Changed words, Unified diff | Changed lines | Line view, inline word view, or a unified diff. |
| Algorithm | Myers, Patience, Histogram | Myers | Diff algorithm. All give a correct diff; they can group changes differently. |
| Treat Windows (CRLF) and Unix (LF) line ends as equal | on/off | off | Lines that differ only in their line end count as unchanged. |

Fixed in the web app: unified diffs use 3 context lines and the header labels `original` and `changed`; line and word views request at most 10,000 runs.

## Output

- A verdict: "The texts are identical." or `+inserted / −deleted lines (n unchanged)` (for words: "words and spaces").
- **Changed lines**: rows with old and new line numbers and `+`/`−` signs. Long unchanged stretches are collapsed to "… n unchanged lines …", keeping 3 lines around each change. A missing final newline is marked "no newline at end". At most 2,000 rows are drawn.
- **Changed words**: the changed text with deletions and insertions marked inline.
- **Unified diff**: the patch text and a **Download .patch** link that saves `changes.patch`.
- **Copy** copies the JSON result (line and word views) or the patch text (unified view).

## Usage

### In the browser

1. Paste the texts into **Original** and **Changed**. **Load sample** restores the sample texts.
2. Choose **Show**, **Algorithm** and, if needed, the CRLF/LF option.
3. Click **Compare**. The module loads on the first run.
4. While it runs, **Cancel** stops the job (the worker is terminated).
5. Click **Copy**, or **Download .patch** in the unified view.

If more than 10,000 runs are found, the page shows "Only the first n changes are shown."; the counts still cover the whole comparison.

### Command line

```sh
toolkit diff compare [options] <old> <new>
toolkit diff unified [options] <old> <new>
```

- `<old>`, `<new>`: UTF-8 files; one of them may be `-` for stdin (not both). Together at most 4 MiB.
- `compare` prints the runs as JSON (UTF-8 byte offsets). Options: `--granularity line|word` (default `line`), `--algorithm myers|patience|histogram` (default `myers`), `--ignore-cr`, `--max-runs <n>` (1–10000, default 2000).
- `unified` prints a unified diff (empty if identical). Options: `-U, --context <n>` (0–100, default 3), `--algorithm`, `--ignore-cr`, `--old-label`, `--new-label` (default: the paths as given).
- Exit codes: 0 texts identical, 1 texts differ, 2 usage error, 3 file I/O error, 4 input rejected, 5 component missing, 6 component failure.

### MCP

Not available.

## Examples

### Sample texts, unified diff

Original:

```text
Grüße aus Köln
The quick brown fox
jumps over the lazy dog.
Line four
Line five
```

Changed:

```text
Grüße aus Köln
The quick red fox
jumps over the lazy dog.
Line five
Line six 🦊
```

With **Show** = Changed lines the verdict is `+2 / −2 lines (3 unchanged)`. The CLI's unified diff:

```sh
toolkit diff unified old.txt new.txt
```

```diff
--- old.txt
+++ new.txt
@@ -1,5 +1,5 @@
 Grüße aus Köln
-The quick brown fox
+The quick red fox
 jumps over the lazy dog.
-Line four
 Line five
+Line six 🦊
```

Exit status is 1 because the texts differ.

## Limits

- Both texts together: 4 MiB of UTF-8.
- At most 200,000 tokens (lines or words) per text.
- Runs listed: 1–10,000 (web app: 10,000; CLI default: 2,000).
- Unified diff: 0–100 context lines; labels at most 1024 bytes without control characters except tab; output at most 16 MiB.
- Browser jobs time out after 60 seconds; the worker is then terminated.

## Errors

| Error | Cause | What to do |
|---|---|---|
| `Input exceeds module byte limit (N > 4194304 bytes)` | Both texts together are over 4 MiB (checked in the page). | Compare smaller parts. |
| `limit-exceeded`: `Input is N bytes; maximum is 4194304 bytes` | Both texts together are over 4 MiB (checked by the module). | Compare smaller parts. |
| `limit-exceeded`: `The … text has N lines; maximum is 200000` | Too many lines or words in one text. | Compare smaller parts, or use line instead of word granularity. |
| `limit-exceeded`: `Unified diff exceeds 16777216 bytes` | The patch would be too large. | Compare smaller parts. |
| `invalid-input`: `The … label must not contain line breaks or control characters` | A CLI `--old-label`/`--new-label` has control characters. | Use a plain label. |
| `Only one of the two inputs can be stdin` | CLI: both inputs are `-`. | Read one text from a file. |
| `Operation cancelled` / `Operation timed out; worker terminated` | **Cancel** clicked, or the job took over 60 seconds. | Run again, or use smaller inputs. |

## Privacy and offline use

Both texts are compared in a Web Worker on your device by the diff WASM module. The server only delivers static files; the tool sends no requests with your data, uses no cookies or analytics, and loads nothing from third-party sites. Nothing is stored; the `.patch` download is created in the browser.

There is no offline cache. The page and module are fetched on first use; after that the tool keeps working without a network until the page is closed, but reloading needs the server. The CLI also runs locally.

## Known limitations

- Myers uses a heuristic with a work limit: very different inputs give a correct but not always minimal diff.
- In word mode a "word" is a run of non-whitespace or a run of whitespace, so changed spacing shows as a change.
- The line view draws at most 2,000 rows; use **Copy** for the full JSON.
- Offsets in the JSON result are UTF-8 byte offsets, not JavaScript string indexes.

## See also

- [Find & replace](../text-regex/TOOL.md)
- [Normalize text](../text-normalize/TOOL.md)
- [Analyze text](../text-analyze/TOOL.md)
- [API reference: diff@0.1.0](../../docs/API.md#diff010)
- [CLI exit codes](../../docs/API.md#cli-exit-codes)
