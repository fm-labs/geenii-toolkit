---
id: encoding-convert
name: Convert encoding
summary: Windows-1252, Shift_JIS, UTF-16 … to UTF-8.
category: encoding
status: stable
version: 0.1.0
module:
  - name: encoding
    version: 0.1.0
    operations: [decode, encode]
hosts:
  web: /encoding-convert/
  cli: toolkit encoding transcode
inputs:
  - "Text file in one of 39 supported encodings (any file type)"
outputs:
  - "The same text as a file in the target encoding (<name>.<encoding>.txt)"
  - "A preview of the decoded text"
limits:
  - "16 MiB input file"
  - "32 MiB output"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - character encoding
  - charset
  - utf-8
  - windows-1252
  - latin-1
  - shift_jis
  - utf-16
  - mojibake
  - bom

description: >-
  Reads a text file saved in a legacy or UTF-16 encoding and saves it as UTF-8 or
  any other of 39 supported encodings. You choose the source encoding (it is not
  guessed), how to handle invalid bytes and characters the target cannot hold, and
  whether a byte-order mark (BOM) is read or written. Encoding names follow the
  WHATWG Encoding Standard, as in browsers.

offline:
  supported: false
  notes: >-
    The page and its WASM module are fetched from the server on first use. Once the
    module is loaded it keeps working without a network until the page is closed,
    but reloading the page needs the server.

on-device-only: true
privacy:
  network-requests: "None with your data. The page and the encoding module are loaded from the same server; nothing is loaded from third-party sites."
  data-stored: none
---

# Convert encoding

Convert encoding fixes files whose text shows up garbled because they were saved in an older character encoding, such as Windows-1252, Shift_JIS or UTF-16. It decodes the file with the encoding you choose, shows a preview, and saves the text in a new encoding, UTF-8 by default.

## Quick start

1. Open `/encoding-convert/` and choose or drop a text file (or click **Use sample**).
2. Set **File is in** to the file's encoding and **Save as** to the target encoding.
3. Click **Convert**, check the preview, then click **Download … file**.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Text file | bytes in the source encoding | yes | Up to 16 MiB. Any file type is accepted. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| File is in | 39 encodings (UTF-8, UTF-16LE/BE, Windows-125x, ISO-8859-x, KOI8, Mac, Shift_JIS, EUC-JP, ISO-2022-JP, GBK, gb18030, Big5, EUC-KR, x-user-defined, …) | Western (Windows-1252) | Encoding used to read the file. |
| Save as | the same 39 encodings | UTF-8 | Encoding of the output file. |
| Invalid bytes | Stop with an error, Replace with � | Stop with an error | Bytes that are invalid in the source encoding stop the conversion or become U+FFFD. |
| Characters the target lacks | Stop with an error, Replace with ?, Write &#NNNN; | Stop with an error | What to do with characters the target encoding cannot represent. |
| A byte-order mark (BOM) in the file decides the encoding | on/off | on | On: a UTF-8 or UTF-16 BOM overrides **File is in** and is removed. Off: only a BOM of the chosen encoding is removed. |
| Write a BOM (UTF-8 and UTF-16 only) | on/off | off | Adds a BOM to the output. |

## Output

- A warning `n character(s) were replaced. Check the source encoding.` when any replacements were made.
- A preview of the decoded text (the first 20,000 characters).
- **Read as** (the encoding actually used, with "(from its BOM)" when a BOM overrode your choice), **BOM** (found BOM and whether it was removed or kept as text), **Saved as**, and **Size** (input → output).
- **Download &lt;encoding&gt; file** saves `<file name without extension>.<encoding in lower case>.txt`, for example `legacy-windows-1252.utf-8.txt`.
- **Copy text** copies the decoded text (not the encoded bytes).

## Usage

### In the browser

1. Choose or drop a file. **Use sample** loads a small Windows-1252 file, `legacy-windows-1252.txt`, built in the page (nothing is fetched).
2. Set **File is in**, **Save as**, the two error policies and the BOM options.
3. Click **Convert**. The module loads on the first run.
4. While it runs, **Cancel** stops the job (the worker is terminated).
5. If the preview looks wrong, pick another **File is in** encoding and convert again.
6. Click **Download … file**, or **Copy text**.

### Command line

```sh
toolkit encoding transcode --from <label> --to <label> [options] [-o <file>] <input>
```

- `<input>`: a file, or `-` for stdin. At most 16 MiB.
- `--from`, `--to`: WHATWG labels such as `utf-8`, `windows-1252`, `latin1`, `shift_jis`, `utf-16le` (case-insensitive).
- `--policy strict|replace` (default `strict`): invalid input bytes.
- `--bom sniff|remove|keep` (default `sniff`): `sniff` lets a UTF-8/UTF-16 BOM override `--from` and removes it; `remove` removes only a BOM matching `--from`; `keep` does no BOM handling.
- `--unmappable strict|question-mark|html-reference` (default `strict`): characters the target cannot represent.
- `--write-bom`: write a BOM (UTF-8 and UTF-16 only).
- `-o, --output`: output file (created new, never overwritten) or `-` for stdout (default). Replacement counts are printed on stderr as a warning.
- Related subcommands: `decode` (to UTF-8), `encode` (from UTF-8 text), `bom` (BOM and UTF-8 validity as JSON), `list` (supported encodings as JSON).
- Exit codes: 0 success, 2 usage error, 3 file I/O error, 4 input rejected (over a limit, invalid bytes, unmappable characters, unknown label), 5 component missing, 6 component failure.

### MCP

Not available.

## Examples

### The sample file

`legacy-windows-1252.txt` contains `Grüße, Café – 10 €` in Windows-1252 (19 bytes). With **File is in** = Windows-1252 and **Save as** = UTF-8, the preview shows `Grüße, Café – 10 €` and the download is `legacy-windows-1252.utf-8.txt`.

Reading the same file as UTF-8 with **Invalid bytes** = Stop with an error fails with `Invalid UTF-8 byte sequence (at byte 2)`.

### Characters the target lacks

Converting the UTF-8 text `€ 😀` to ISO-8859-2:

- Stop with an error: `'€' (U+20AC) cannot be represented in ISO-8859-2 (at byte 0)`.
- Write &#NNNN;: the output is `&#8364; &#128512;`.

```sh
toolkit encoding transcode --from utf-8 --to iso-8859-2 --unmappable html-reference in.txt -o out.txt
```

## Limits

- Input: 16 MiB. Larger files are rejected before reading (`File exceeds 16.00 MiB`).
- Output: 32 MiB.
- Encoding labels: at most 64 bytes.
- Browser jobs time out after 60 seconds; the worker is then terminated.

## Errors

| Error | Cause | What to do |
|---|---|---|
| `Choose a file or use the sample first.` | No file selected. | Choose a file. |
| `File exceeds 16.00 MiB` | File over 16 MiB. | Split the file. |
| `malformed-data`: `Invalid <encoding> byte sequence` (with byte offset) | The file is not valid in the source encoding. | Pick the right source encoding, or set **Invalid bytes** to Replace with �. |
| `invalid-input`: `'c' (U+XXXX) cannot be represented in <encoding>` (with byte offset) | The target encoding lacks a character. | Choose UTF-8, or set **Characters the target lacks** to ? or &#NNNN;. |
| `invalid-input`: `<encoding> has no byte-order mark` | **Write a BOM** with a target other than UTF-8 or UTF-16. | Turn off **Write a BOM**. |
| `unsupported-format`: `Unknown encoding label "…"` | CLI label not recognized. | Run `toolkit encoding list` for valid names. |
| `limit-exceeded`: `Output exceeds 33554432 bytes` | Converted output over 32 MiB. | Split the file. |
| `Operation cancelled` / `Operation timed out; worker terminated` | **Cancel** clicked, or the job took over 60 seconds. | Run again, or use a smaller file. |

## Privacy and offline use

The file is read and converted in a Web Worker on your device by the encoding WASM module; it is never uploaded. The server only delivers static files; the tool sends no requests with your data, uses no cookies or analytics, and loads nothing from third-party sites. Nothing is stored; the download is created in the browser.

There is no offline cache. The page and module are fetched on first use; after that the tool keeps working without a network until the page is closed, but reloading needs the server. The CLI also runs locally.

## Known limitations

- The source encoding is never guessed; only a BOM can override your choice.
- Labels follow the WHATWG Encoding Standard: "Latin-1", `iso-8859-1` and "ASCII" all mean Windows-1252. The `replacement` encoding is not offered.
- The web app has no option to keep a BOM as text in all cases; the CLI's `--bom keep` does.
- The web app decodes and then encodes in two steps; the decoded text (as UTF-8) also counts against the 16 MiB module limit in the second step.
- The preview is cut after 20,000 characters; the download contains the full text.

## See also

- [Normalize text](../text-normalize/TOOL.md)
- [Analyze text](../text-analyze/TOOL.md)
- [Compare text](../text-diff/TOOL.md)
- [API reference: encoding@0.1.0](../../docs/API.md#encoding010)
- [CLI exit codes](../../docs/API.md#cli-exit-codes)
