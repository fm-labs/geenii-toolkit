---
id: image-convert
name: Convert image
summary: PNG, JPEG and WebP conversion.
category: image
status: stable
version: 0.2.0
module:
  - name: image
    version: 0.2.0
    operations: [probe, convert]
hosts:
  web: /image-convert/
  cli: toolkit image convert
inputs:
  - "Still image file: PNG, JPEG or WebP (image/png, image/jpeg, image/webp)"
outputs:
  - "One image file in the chosen format: PNG, JPEG or WebP"
limits:
  - "32 MiB input file"
  - "8,192 px per edge and 16 million pixels"
  - "64 MiB encoded output"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - image
  - convert
  - png
  - jpeg
  - jpg
  - webp
  - format

description: >-
  Converts a still image between PNG, JPEG and WebP. PNG and WebP output is
  lossless; JPEG output is lossy with an adjustable quality (1 to 100, default 85)
  and fills transparency with white. Metadata is not kept and pixels are reduced
  to 8-bit RGBA.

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

# Convert image

Convert image changes the file format of a still image between PNG, JPEG and WebP. Use it to turn a PNG screenshot into a smaller JPEG, or a JPEG or WebP into a PNG. Decoding and encoding run in a WebAssembly module in a Web Worker on your device.

## Quick start

1. Open `/image-convert/` and choose or drop an image (or click **Use sample**).
2. Pick an **Output format**; for JPEG, set the **JPEG quality**.
3. Click **Convert image**, then **Download image** to save the result.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Source image | PNG, JPEG or WebP file | yes | Up to 32 MiB, 8,192 px per edge and 16 million pixels. Still images only. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Output format | WebP (lossless), PNG, JPEG | WebP (lossless) | Target format of the output file. |
| JPEG quality | 1–100 | 85 | JPEG encoder quality. Shown only when the output format is JPEG. |

## Output

One image in the chosen format, shown as a preview together with the source and output dimensions and format, input size, output size and the size change in percent. **Download image** saves it under the source file name with the new extension (`.png`, `.jpg` or `.webp`), for example `photo.png` becomes `photo.jpg`. The image has the same width and height as the source.

## Usage

### In the browser

1. Choose a file with the file picker or drop it on the drop area. **Use sample** generates a 640 × 360 PNG (`toolkit-sample.png`) on the page; no image is fetched.
2. Select the output format and, for JPEG, the quality.
3. Click **Convert image**. The module is loaded on the first run; its state is shown in the panel header ("Not loaded", "Loading…", "Loaded").
4. Click **Cancel** while a job runs to stop it; this terminates the worker.
5. Click **Download image** to save the result.

### Command line

```sh
toolkit image convert INPUT -o OUTPUT --format png|jpeg|webp [--quality N]
```

- `INPUT`: image file, or `-` for stdin.
- `-o, --output`: output file, or `-` for stdout. An existing file is never overwritten.
- `--format`: `png`, `jpeg` or `webp` (required).
- `--quality`: JPEG quality 1–100, default 85. It must be in range even for PNG and WebP.
- `toolkit image info INPUT` prints the width, height and format as JSON.
- `--components DIR` (global) sets the component directory (default `$TOOLKIT_COMPONENT_DIR` or `./dist/components`).

Exit codes: 0 success, 2 usage error, 3 file I/O error (cannot read input or create output), 4 input rejected (over a limit or refused by the module; the message shows its code and byte offset), 5 component missing or wrong version, 6 component failure.

### MCP

Not available.

## Examples

### PNG to JPEG

Input `screenshot.png`, output format JPEG, quality 85. Result: `screenshot.jpg` with the same dimensions; transparent areas become white.

```sh
toolkit image convert screenshot.png --format jpeg --quality 85 -o screenshot.jpg
```

### JPEG to lossless WebP

```sh
toolkit image convert photo.jpg --format webp -o photo.webp
```

## Limits

- Source file at most 32 MiB. The page refuses a larger file before loading the module ("File exceeds 32.00 MiB"); the CLI rejects it with exit code 4.
- At most 8,192 px per edge and 16 million pixels (`limit-exceeded`).
- Encoded output at most 64 MiB (`limit-exceeded`).
- Decoder memory requests are limited to 128 MiB where the decoder supports it.
- In the browser an operation that runs longer than 60 seconds is stopped and the worker terminated.

## Errors

| Error | Cause | What to do |
|---|---|---|
| `unsupported-format` ("Unsupported image format; use PNG, JPEG or WebP") | The file is not PNG, JPEG or WebP, or uses a codec feature the decoder does not support. | Use a PNG, JPEG or WebP file. |
| `malformed-data` | The image data is damaged or truncated. | Re-export the image from its source. |
| `limit-exceeded` | Source over 32 MiB, dimensions over 8,192 px per edge or 16 million pixels, or output over 64 MiB. | Use a smaller image. |
| `invalid-input` ("JPEG quality must be 1..100") | Quality outside 1–100. | Enter a quality from 1 to 100. |
| "Choose a file or use the sample first." | No file was selected. | Choose a file or click **Use sample**. |
| "Operation cancelled" | **Cancel** was clicked. | Run the conversion again. |
| "Operation timed out; worker terminated" | The job took longer than 60 seconds. | Try a smaller image. |

When an error has a byte position, the page adds "(at byte N)" to the message.

## Privacy and offline use

The image is read and converted in a Web Worker on your device; it is never uploaded. The server only delivers static files, and the tool makes no requests with your data, uses no cookies or analytics and loads nothing from third-party sites. Nothing is stored. The page and its WASM module are fetched from the server on first use; after that the module keeps working without a network until the page is closed, but reloading needs the server.

## Known limitations

- Still images only: animated PNG or WebP may yield a single frame or be rejected.
- Metadata, ICC color profiles and EXIF orientation are not kept; EXIF rotation is not applied.
- Pixels are converted to 8-bit RGBA, so high-bit-depth or color-managed images may change appearance. Not intended for archival fidelity.
- JPEG has no transparency: transparent pixels are composited over white.
- The image keeps its dimensions; use [Resize image](../image-resize/TOOL.md) to change them.

## See also

- [Resize image](../image-resize/TOOL.md)
- [QR code generator](../qr-code/TOOL.md)
- [API reference: image module](../../docs/API.md#image020)
- [API reference: errors](../../docs/API.md#errors)
- [API reference: CLI exit codes](../../docs/API.md#cli-exit-codes)
