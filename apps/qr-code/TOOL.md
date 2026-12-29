---
id: qr-code
name: QR code generator
summary: Turn a link or text into a QR code; save it as PNG or SVG.
category: image
status: stable
version: 0.1.0
module:
  - name: qr
    version: 0.1.0
    operations: [encode, svg, png]
hosts:
  web: /qr-code/
  cli: "toolkit qr info|svg|png|terminal"
inputs:
  - "Text or link, UTF-8, 1 byte to 4 KiB"
outputs:
  - "PNG image (image/png, 1-bit indexed)"
  - "SVG image (image/svg+xml)"
limits:
  - "4 KiB of UTF-8 text"
  - "2,953 bytes of text at Low error correction, 1,273 at High (byte mode)"
  - "PNG at most 4,096 px per edge"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - qr
  - qr code
  - barcode
  - link
  - url
  - png
  - svg

description: >-
  Turns a link or any text into a QR code (versions 1 to 40) and saves it as PNG
  or SVG. Options are the error correction level, pixels per module, margin
  (quiet zone), dark and light colors, a transparent background and a minimum
  symbol version. Text is stored as UTF-8.

offline:
  supported: false
  notes: >-
    The page and its WASM module are fetched from the server on first use. Once the
    module is loaded it keeps working without a network until the page is closed,
    but reloading the page needs the server. There is no service worker or offline cache.

on-device-only: true
privacy:
  network-requests: none
  data-stored: none
---

# QR code generator

QR code generator turns a link or any text into a QR code (ISO/IEC 18004 Model 2, versions 1–40) and saves it as PNG or SVG. Use it to put a URL, Wi-Fi details or a short note on a poster, slide or label. The text is split into numeric, alphanumeric and byte segments, so digits and upper-case text fit more.

## Quick start

1. Open `/qr-code/` and enter text or a link (the field starts with `https://example.com/`).
2. Optionally change the error correction, size, margin or colors.
3. Click **Generate**, then **Download PNG** or **Download SVG**.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Text or link | UTF-8 text | yes | 1 byte to 4 KiB. Must fit a version 40 symbol at the chosen error correction level. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Error correction | Low (~7 %), Medium (~15 %), Quartile (~25 %), High (~30 %) | Medium | Share of the code that can be restored when covered or damaged. Higher levels make a larger code. |
| Pixels per module (PNG) | 1–64 | 8 | Size of one module in pixels; also sets the SVG `width`/`height`. |
| Margin (modules) | 0–16 | 4 | Light modules around the code (quiet zone). Scanners expect 4. |
| Dark color | color | `#000000` | Color of dark modules. |
| Light color | color | `#ffffff` | Color of light modules and background. Disabled when the background is transparent. |
| Minimum size (version) | 1–40 | 1 | Smallest symbol version to use; a larger one is used if the text needs it. |
| Transparent background | on/off | off | No background: light modules are fully transparent. |

## Output

- A preview of the PNG.
- Facts: version and size in modules, error correction level, content size and segment modes (digits, upper-case letters and digits, bytes), capacity used in percent, and the PNG size in pixels and bytes.
- Warnings when the margin is under 4 modules, the colors are inverted or have low contrast, or the dark color is light on a transparent background.
- **Download PNG** and **Download SVG**. The file name is the host name of an `http(s)://` link (for example `example.com.png`), otherwise `qr-code.png` / `qr-code.svg`.
- **Copy SVG** copies the SVG markup.

PNG and SVG output is deterministic. The PNG is 1-bit indexed (a `tRNS` chunk only for translucent colors); the SVG is SVG 1.1 with a `viewBox` in modules and one `<path>`.

## Usage

### In the browser

1. Type or paste the text. **Load sample** fills in a Wi-Fi network string (`WIFI:T:WPA;S:Café Gäste;P:…;;`).
2. Set the options. The light color field is disabled while **Transparent background** is on.
3. Click **Generate**. The module is loaded on the first run; its state is shown in the panel header.
4. Click **Cancel** while a job runs to stop it; this terminates the worker.
5. Download the PNG or SVG, or click **Copy SVG**.

### Command line

```sh
toolkit qr info|svg|png|terminal [FILE | --text TEXT] [-e LEVEL] [--min-version N]
```

- Source: `FILE` (`-` for stdin; one trailing line break is removed) or `-t, --text TEXT` (used as given).
- `-e, --ec`: `low`, `medium`, `quartile` or `high` (default `medium`).
- `--min-version N`: smallest version, 1–40 (default 1).
- `info` prints version, error correction level, size, segments, data bits and capacity bits as JSON.
- `svg` and `png`: `--scale N` (1–64, default 8), `--quiet-zone N` (0–16, default 4), `--dark COLOR` (default `#000000`), `--light COLOR` (default `#ffffff`), `-o, --output` (default `-`, stdout; an existing file is never overwritten). Colors are `#rgb`, `#rrggbb`, `#rrggbbaa` or `transparent` (light only).
- `terminal` prints the code with half-block characters and a 2-module margin, light modules as blocks for dark terminals; `--invert` draws dark modules as blocks.

Exit codes: 0 success, 2 usage error, 3 file I/O error, 4 input rejected (over a limit, not UTF-8, or refused by the module; the message shows its code), 5 component missing or wrong version, 6 component failure.

### MCP

Not available.

## Examples

### Link as PNG with high error correction

```sh
toolkit qr png --text "https://example.com/" --ec high -o link.png
```

In the browser: text `https://example.com/`, Error correction High, then **Download PNG** saves `example.com.png`.

### SVG with a transparent background

```sh
toolkit qr svg url.txt --dark '#036' --light transparent -o link.svg
```

## Limits

- Text 1 byte to 4 KiB of UTF-8 (`limit-exceeded` over 4 KiB).
- Capacity of the largest symbol (version 40) in byte mode: Low 2,953, Medium 2,331, Quartile 1,663, High 1,273 bytes. Digits and upper-case text fit more.
- PNG at most 4,096 px per edge (`limit-exceeded`). The page always builds the PNG, so this applies there even if you only want the SVG.
- In the browser an operation that runs longer than 60 seconds is stopped and the worker terminated.

## Errors

| Error | Cause | What to do |
|---|---|---|
| "Enter some text or a link first." / `invalid-input` ("Enter some text to encode") | The text is empty. | Enter text. |
| `limit-exceeded` ("The text (N bytes) does not fit in a QR code at error correction level …") | Text too long for version 40 at the chosen level. | Shorten the text or choose a lower level. |
| `limit-exceeded` ("The image would be N×N pixels; maximum is 4096 per edge. …") | Scale and margin make the PNG too large. | Lower the scale or the quiet zone. |
| `invalid-input` ("Scale must be 1 to 64 pixels per module; …" / "Quiet zone must be 0 to 16 modules; …" / "Minimum version must be 1 to 40; …") | A number is out of range. | Enter a value in range. |
| `invalid-input` ("Dark and light colors must differ") | Same dark and light color. | Choose different colors. |
| `invalid-input` ("The dark color must not be fully transparent") | CLI dark color with alpha 0 or `transparent`. | Use an opaque dark color. |
| "… must be a whole number from X to Y." | A number field on the page is empty or out of range. | Enter a whole number in range. |
| "Operation cancelled" / "Operation timed out; worker terminated" | **Cancel** was clicked, or the job took over 60 seconds. | Generate again. |

## Privacy and offline use

The text is encoded in a Web Worker on your device; it is never uploaded. The server only delivers static files, and the tool makes no requests with your data, uses no cookies or analytics and loads nothing from third-party sites. Nothing is stored. The page and its WASM module are fetched from the server on first use; after that the module keeps working without a network until the page is closed, but reloading needs the server.

## Known limitations

- Kanji mode is never used and no ECI header is written; readers detect UTF-8, as with other common generators.
- The page's color pickers are opaque; translucent colors (`#rrggbbaa`) are only available in the CLI.
- Inverted colors (light modules darker than dark ones), low contrast or a margin under 4 modules may not scan; the page warns but still generates.
- On a transparent background the code only scans when placed on something lighter than the dark color.

## See also

- [Convert image](../image-convert/TOOL.md)
- [Resize image](../image-resize/TOOL.md)
- [CSV viewer & converter](../csv-convert/TOOL.md)
- [API reference: qr module](../../docs/API.md#qr010)
- [API reference: errors](../../docs/API.md#errors)
- [API reference: CLI exit codes](../../docs/API.md#cli-exit-codes)
