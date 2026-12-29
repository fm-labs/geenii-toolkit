---
id: text-normalize
name: Normalize text
summary: NFC or NFKC Unicode normalization.
category: text
status: stable
version: 0.2.0
module:
  - name: text
    version: 0.2.0
    operations: [normalize]
hosts:
  web: /text-normalize/
  cli: toolkit text normalize
inputs:
  - "UTF-8 text, pasted into a text field"
outputs:
  - "Normalized UTF-8 text"
limits:
  - "4 MiB UTF-8 input"
  - "4 MiB UTF-8 output"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - unicode normalization
  - nfc
  - nfkc
  - composition
  - full-width
  - ligature

description: >-
  Converts text to Unicode Normalization Form C (canonical composition) or KC
  (compatibility composition), so that text that looks the same also compares
  equal. Use NFC to unify composed and decomposed accents; use NFKC to also fold
  compatibility characters such as full-width letters, ligatures and circled digits.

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

# Normalize text

Normalize text rewrites a text in a Unicode normalization form. The same visible character can be stored in different ways, for example `é` as one code point or as `e` plus a combining accent. After normalization, equivalent text has the same code points, so search, comparison and de-duplication behave as expected.

## Quick start

1. Open `/text-normalize/`. A sample text is already in the **Text** field.
2. Choose **Form**: `NFC — canonical` or `NFKC — compatibility`.
3. Click **Normalize text**, then **Copy text**.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Text | UTF-8 text | yes | Up to 4 MiB. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Form | `nfc` (NFC — canonical), `nfkc` (NFKC — compatibility) | `nfc` | NFC composes canonically equivalent sequences. NFKC also replaces compatibility characters (full-width letters, ligatures, circled digits) with their plain forms. |

## Output

- A summary: **Form**, **Changed** (Yes/No, whether the output differs from the input), and **Input** / **Output** size in bytes and Unicode scalars.
- The normalized text.
- **Copy text** copies the normalized text. There is no file download.

## Usage

### In the browser

1. Paste text into **Text**. **Load sample** restores the sample text.
2. Choose **Form**.
3. Click **Normalize text**. The module loads on the first run.
4. While it runs, **Cancel** stops the job (the worker is terminated).
5. Check **Changed** and the sizes, then click **Copy text**.

### Command line

```sh
toolkit text normalize [--form nfc|nfkc] <input>
```

- `<input>`: a UTF-8 file, or `-` for stdin. At most 4 MiB.
- `--form`: `nfc` (default) or `nfkc`.
- Writes the normalized UTF-8 text to stdout.
- Exit codes: 0 success, 2 usage error, 3 file I/O error, 4 input rejected (over 4 MiB, not UTF-8, or refused by the module), 5 component missing, 6 component failure.

### MCP

Not available.

## Examples

### Sample text with NFC

Input (the page's sample; the last word is `cafe` followed by U+0301 COMBINING ACUTE ACCENT):

```text
Ｆｉｅｌｄｋｉｔ ① — the ﬁle is café (café).
```

NFC output:

```text
Ｆｉｅｌｄｋｉｔ ① — the ﬁle is café (café).
```

Only the decomposed `é` is composed; the full-width letters, `①` and the `ﬁ` ligature are kept.

### Sample text with NFKC

```text
Fieldkit 1 — the file is café (café).
```

Full-width letters become ASCII, `①` becomes `1` and `ﬁ` becomes `fi`.

### Command line

```sh
toolkit text normalize --form nfkc input.txt > output.txt
```

## Limits

- Input: 4 MiB of UTF-8. Larger input is rejected before the module runs.
- Output: 4 MiB of UTF-8. NFKC can make text longer; output over the limit is an error.
- Browser jobs time out after 60 seconds; the worker is then terminated.

## Errors

| Error | Cause | What to do |
|---|---|---|
| `Input exceeds module byte limit (N > 4194304 bytes)` | Text is over 4 MiB (checked in the page). | Normalize a shorter text. |
| `limit-exceeded`: `Input is N bytes; maximum is 4194304 bytes` | Text is over 4 MiB (checked by the module). | Normalize a shorter text. |
| `limit-exceeded`: `Normalized output exceeds 4194304 bytes` | The normalized text grew past 4 MiB. | Split the text into parts. |
| `input must be valid UTF-8 (invalid byte at N)` | CLI input file is not UTF-8. | Convert it first with [Convert encoding](../encoding-convert/TOOL.md). |
| `Operation cancelled` | **Cancel** was clicked. | Run again. |
| `Operation timed out; worker terminated` | The job took over 60 seconds. | Try a smaller input. |

## Privacy and offline use

The text is processed in a Web Worker on your device by the text WASM module. The server only delivers static files; the tool sends no requests with your data, uses no cookies or analytics, and loads nothing from third-party sites. Nothing is stored.

There is no offline cache. The page and module are fetched on first use; after that the tool keeps working without a network until the page is closed, but reloading needs the server. The CLI also runs locally.

## Known limitations

- Only NFC and NFKC are offered; the decomposed forms NFD and NFKD are not.
- NFKC can change meaning or formatting (for example superscripts, circled numbers, ligatures). Use NFC unless you want that folding.
- Normalization does not change case or remove whitespace.

## See also

- [Analyze text](../text-analyze/TOOL.md)
- [Compare text](../text-diff/TOOL.md)
- [Convert encoding](../encoding-convert/TOOL.md)
- [API reference: text@0.2.0](../../docs/API.md#text020)
