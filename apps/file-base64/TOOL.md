---
id: file-base64
name: File ⇄ Base64
summary: Encode files as Base64 or data URLs, and decode them back.
category: encoding
status: stable
version: 0.1.0
module:
  - name: base64
    version: 0.1.0
    operations: [encode, decode, encodeDataUrl, decodeDataUrl]
hosts:
  web: /file-base64/
  cli: toolkit base64 encode
  mcp: [base64_encode, base64_decode, data_url_encode, data_url_decode, file_base64_encode, file_data_url]
inputs:
  - "Any file (encode)"
  - "Base64 text or a data: URL, pasted or as a UTF-8 text file (decode)"
outputs:
  - "Base64, Base64url or data: URL text (copy, or download as .b64.txt / .dataurl.txt)"
  - "Decoded file (download; copy when it is UTF-8 text)"
limits:
  - "48 MiB input (file to encode or text to decode)"
  - "64 MiB output"
  - "Line length 0 or 4-1024 characters"
  - "Media type at most 255 bytes"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - base64
  - base64url
  - data url
  - encode
  - decode
  - rfc 4648
  - rfc 2397
  - mime

description: >-
  Encodes any file as standard Base64, URL-safe Base64url or a data: URL, and decodes
  Base64 or data: URLs back into a downloadable file. Encoding options cover padding
  and line breaks for MIME (76) or PEM (64); decoding can restrict the alphabet and
  padding and reports the byte offset of the first invalid character.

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

# File ⇄ Base64

Converts a file to Base64 text or a `data:` URL, for example to embed an image in CSS or JSON, and converts Base64 or a data URL back to a file. Base64 is an encoding, not encryption: anyone can decode it.

## Quick start

1. Open `/file-base64/` and pick a **Direction**.
2. Provide a file to encode, or paste Base64 / a data URL to decode.
3. Click **Convert**, then **Copy** or the download link.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| File (encode) | any file type | yes | At most 48 MiB. **Use sample** loads `greeting.txt` (`Grüße 👋` and a newline). |
| Base64 text or data URL (decode) | text | yes, or a file | Pasted text takes precedence over a chosen file. Input starting with `data:` is read as a data URL. **Use sample** pastes `data:text/plain;charset=utf-8;base64,R3LDvMOfZSDwn5GLCg==`. |
| File (decode) | UTF-8 text file | if nothing is pasted | Must contain Base64 text or a data URL; at most 48 MiB. |

## Options

Encode (File → Base64):

| Option | Values | Default | Effect |
|---|---|---|---|
| Output | Base64 (standard), Base64url (URL- and filename-safe), Data URL | Base64 (standard) | Alphabet `+ /`, alphabet `- _`, or `data:<type>;base64,…`. |
| Line breaks | One line, Every 76 characters (MIME), Every 64 characters (PEM) | One line | Inserts `\n` after every N characters (Base64 and Base64url only). |
| Media type (data URL) | `type/subtype` with optional `;name=value` the type the browser reports for the file | If still empty, `application/octet-stream` is used. |
| Pad with "=" | on/off | on | Appends `=` to a multiple of 4 characters (Base64 and Base64url only). |

Data URLs always use padded standard Base64 on one line.

Decode (Base64 / data URL → File):

| Option | Values | Default | Effect |
|---|---|---|---|
| Alphabet | Detect (standard or URL-safe), Standard only, URL-safe only | Detect | Detect accepts either, but not both mixed in one input. |
| "=" padding | Optional, Required, Not allowed | Optional | Optional: may be absent, but must be exact when present. |
| Ignore spaces and line breaks | on/off | on | Off: whitespace is an error. |

These options do not apply to data URLs, which are decoded forgivingly.

## Output

- Encode: a preview of the text (first 20,000 characters), file name, format and size before and after. **Copy** copies the full text; **Download as text file** saves `<name>.b64.txt` or `<name>.dataurl.txt`.
- Decode: a text preview when the bytes are UTF-8, then source, alphabet/padding/whitespace (Base64) or media type/payload kind (data URL), size, content kind and the first 64 bytes as hex. **Download** saves `decoded.<ext>` (pasted input) or the source file's name with a new extension; the extension comes from the data URL's media type, else `txt` for UTF-8 text, else `bin`. **Copy** is offered only for UTF-8 text.

## Usage

### In the browser

1. Choose **File → Base64** or **Base64 / data URL → File**.
2. Provide the input, or click **Use sample**.
3. Set the options for that direction.
4. Click **Convert**. While it runs, **Cancel** stops the job.
5. Copy the result or use the download link.

### Command line

```sh
toolkit base64 encode [--url-safe] [--no-padding] [--wrap N] [-o OUT] <input>
toolkit base64 decode [--alphabet any|standard|url-safe] [--padding optional|required|forbidden] [--strict-whitespace] [-o OUT] <input>
toolkit base64 data-url [--media-type TYPE] [-o OUT] <input>
toolkit base64 parse-data-url [--json] [-o OUT] <input>
```

- `encode` reads a file (`-` for stdin) and writes Base64 without a trailing newline; `--wrap` defaults to 0 (one line).
- `decode` skips whitespace unless `--strict-whitespace`; decoded bytes are written raw.
- `data-url` writes `data:<type>;base64,…` (default type `application/octet-stream`).
- `parse-data-url` writes the payload bytes, or with `--json` prints `{"mediaType", "base64", "bytes"}`.
- `-o`/`--output` defaults to stdout and never overwrites a file.
- Exit codes: 0 success, 2 usage error, 3 file I/O error, 4 input rejected (over a limit or refused by the module, with code and offset), 5 component missing or wrong version, 6 component failure.

### MCP

Six read-only tools. Inline tools accept at most 4 MiB; file tools read files up to 3 MiB and are only offered with `--root`.

| Tool | Arguments | Result |
|---|---|---|
| `base64_encode` | `input`, `inputEncoding` (utf-8 \| hex), `alphabet`, `padding` (default true), `lineLength` | `{base64, inputBytes}` |
| `base64_decode` | `base64`, `alphabet` (default any), `padding` (default optional), `ignoreWhitespace` (default true), `output` (auto \| utf-8 \| hex) | `{size, encoding, data, alphabet, padded, whitespace}` |
| `data_url_encode` | `input`, `inputEncoding`, `mediaType` | `{dataUrl, mediaType, inputBytes}` |
| `data_url_decode` | `dataUrl`, `output` | `{size, encoding, data, mediaType, base64}` |
| `file_base64_encode` | `path`, `alphabet`, `padding`, `lineLength` | `{path, bytes, base64}` |
| `file_data_url` | `path`, `mediaType` (default: guessed from the extension) | `{path, bytes, mediaType, dataUrl}` |

```json
{ "name": "file_data_url", "arguments": { "path": "assets/logo.png" } }
```

## Examples

### Text file as a data URL

```sh
toolkit base64 data-url --media-type 'text/plain;charset=utf-8' greeting.txt
```

```text
data:text/plain;charset=utf-8;base64,R3LDvMOfZSDwn5GLCg==
```

### Invalid character

Decoding `Zm9v!` fails with `malformed-data: '!' is not a base64 character` at byte 4 (CLI exit code 4).

## Limits

- Input at most 48 MiB (file to encode, or text to decode); larger input is `limit-exceeded`. The page rejects larger files with `File exceeds 48.00 MiB`.
- Output at most 64 MiB (`limit-exceeded`).
- Line length 0 or 4–1024; other values are `invalid-input`.
- Media type at most 255 bytes, RFC 2045 tokens only (no spaces or quoted strings).

## Errors

| Error | Cause | What to do |
|---|---|---|
| `malformed-data`: '…' is not a base64 character | Character outside the alphabet (offset shown) | Remove it, or check the alphabet. |
| `malformed-data`: … is not allowed: … alphabet | Mixed alphabets, or wrong alphabet for the chosen option | Use **Detect**, or fix the input. |
| `malformed-data`: Data after '=' padding / Wrong padding / Missing padding / '=' padding is not allowed | Padding does not match the policy | Fix the `=` characters or change **"=" padding**. |
| `malformed-data`: Truncated input / Non-canonical input | Single leftover character, or non-zero trailing bits (e.g. `Zh==`) | Check the input was copied completely. |
| `malformed-data`: A data: URL needs a ',' between the media type and the data | No `,` in the data URL | Fix the URL. |
| `invalid-input`: Invalid media type: … | Media type not `type/subtype[;name=value]` | Correct the media type. |
| The chosen file is not UTF-8 text. Choose a file containing Base64 text. | Decode from a binary file | Choose a text file with Base64. |
| `limit-exceeded` | Input over 48 MiB or output over 64 MiB | Use a smaller file. |

## Privacy and offline use

Encoding and decoding run in a Web Worker on your device; files are never uploaded. The server only delivers the page and the WASM module; the tool sends no requests with your data, sets no cookies, uses no analytics and loads nothing from third-party sites. Nothing is stored.

There is no offline cache: the page and module must be fetched from the server. After the module has loaded, it keeps working without a network until the page is closed. The CLI and the MCP server (a proof of concept; file tools only with `--root`) also run locally.

## Known limitations

- Data URL decoding follows WHATWG fetch rules: whitespace skipped, either alphabet, padding optional, trailing bits ignored; a missing media type becomes `text/plain;charset=US-ASCII`.
- Base64 error offsets in a data URL are lost when the payload contains `%` escapes.
- The page shows at most 20,000 characters of the result; Copy and Download contain all of it.

## See also

- [File checksum](../hash-checksum/TOOL.md)
- [API reference: base64](../../docs/API.md#base64010)
- [MCP server](../../docs/MCP.md)
- [CLI exit codes](../../docs/API.md#cli-exit-codes)
