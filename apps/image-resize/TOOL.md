---
id: image-resize
name: Resize image
summary: Resize to exact pixel dimensions.
category: image
status: stable
version: 0.2.0
module:
  - name: image
    version: 0.2.0
    operations: [probe, resize]
hosts:
  web: /image-resize/
  cli: toolkit image resize
inputs:
  - "Still image file: PNG, JPEG or WebP (image/png, image/jpeg, image/webp)"
outputs:
  - "One image file of the requested width and height, as PNG, JPEG or WebP"
limits:
  - "32 MiB input file"
  - "8,192 px per edge and 16 million pixels (source and target)"
  - "64 MiB encoded output"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - image
  - resize
  - scale
  - thumbnail
  - dimensions
  - png
  - jpeg
  - webp

description: >-
  Resizes a still PNG, JPEG or WebP image to an exact width and height and saves
  it as PNG, JPEG or WebP. The aspect ratio is not preserved unless the requested
  size matches it. JPEG quality is adjustable (1 to 100, default 85); PNG and WebP
  output is lossless.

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

# Resize image

Resize image scales a still image to an exact width and height in pixels and saves it as PNG, JPEG or WebP. Use it to make thumbnails or to fit an image to required dimensions. Resizing uses triangle filtering and runs in a WebAssembly module in a Web Worker on your device.

## Quick start

1. Open `/image-resize/` and choose or drop an image (or click **Use sample**).
2. Enter **Width (px)** and **Height (px)** and pick an **Output format**.
3. Click **Resize image**, then **Download image** to save the result.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Source image | PNG, JPEG or WebP file | yes | Up to 32 MiB, 8,192 px per edge and 16 million pixels. Still images only. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Width (px) | 1–8,192 | 320 | Output width. |
| Height (px) | 1–8,192 | 180 | Output height. Width × height must not exceed 16 million pixels. |
| Output format | WebP (lossless), PNG, JPEG | WebP (lossless) | Target format of the output file. |
| JPEG quality | 1–100 | 85 | JPEG encoder quality. Shown only when the output format is JPEG. |

## Output

One image of exactly the requested width and height, shown as a preview together with the source and output dimensions and format, input size, output size and the size change in percent. **Download image** saves it under the source file name with the extension of the output format (`.png`, `.jpg` or `.webp`).

## Usage

### In the browser

1. Choose a file with the file picker or drop it on the drop area. **Use sample** generates a 640 × 360 PNG (`toolkit-sample.png`) on the page; no image is fetched.
2. Enter the width and height, select the output format and, for JPEG, the quality.
3. Click **Resize image**. The module is loaded on the first run; its state is shown in the panel header ("Not loaded", "Loading…", "Loaded").
4. Click **Cancel** while a job runs to stop it; this terminates the worker.
5. Click **Download image** to save the result.

### Command line

```sh
toolkit image resize INPUT -o OUTPUT --width W --height H --format png|jpeg|webp [--quality N]
```

- `INPUT`: image file, or `-` for stdin.
- `-o, --output`: output file, or `-` for stdout. An existing file is never overwritten.
- `--width`, `--height`: output size in pixels (required).
- `--format`: `png`, `jpeg` or `webp` (required).
- `--quality`: JPEG quality 1–100, default 85. It must be in range even for PNG and WebP.
- `toolkit image info INPUT` prints the source width, height and format as JSON, useful to compute a size with the same aspect ratio.
- `--components DIR` (global) sets the component directory (default `$TOOLKIT_COMPONENT_DIR` or `./dist/components`).

Exit codes: 0 success, 2 usage error, 3 file I/O error (cannot read input or create output), 4 input rejected (over a limit or refused by the module; the message shows its code and byte offset), 5 component missing or wrong version, 6 component failure.

### MCP

Not available.

## Examples

### Thumbnail as JPEG

Input `photo.png` (640 × 400), width 320, height 200, output JPEG, quality 85. Result: a 320 × 200 JPEG with the same aspect ratio.

```sh
toolkit image resize photo.png --width 320 --height 200 --format jpeg --quality 85 -o thumb.jpg
```

### Exact size that changes the aspect ratio

The sample image (640 × 360) resized to 300 × 300 is stretched vertically, because the requested size does not match the source aspect ratio.

## Limits

- Source file at most 32 MiB. The page refuses a larger file before loading the module ("File exceeds 32.00 MiB"); the CLI rejects it with exit code 4.
- Source and target: at most 8,192 px per edge and 16 million pixels (`limit-exceeded`). The page checks the target first: "Resize cannot exceed 16 megapixels".
- Encoded output at most 64 MiB (`limit-exceeded`).
- Decoder memory requests are limited to 128 MiB where the decoder supports it.
- In the browser an operation that runs longer than 60 seconds is stopped and the worker terminated.

## Errors

| Error | Cause | What to do |
|---|---|---|
| `unsupported-format` ("Unsupported image format; use PNG, JPEG or WebP") | The file is not PNG, JPEG or WebP, or uses a codec feature the decoder does not support. | Use a PNG, JPEG or WebP file. |
| `malformed-data` | The image data is damaged or truncated. | Re-export the image from its source. |
| `limit-exceeded` ("Image exceeds 8192px per edge or 16000000 pixels") | Source or target dimensions over the caps, source over 32 MiB, or output over 64 MiB. | Choose a smaller size or a smaller image. |
| `invalid-input` ("Image dimensions must be positive") | Width or height is 0. | Enter 1 or more. |
| `invalid-input` ("JPEG quality must be 1..100") | Quality outside 1–100. | Enter a quality from 1 to 100. |
| "Resize cannot exceed 16 megapixels" | Width × height over 16,000,000 (checked on the page). | Reduce width or height. |
| "Choose a file or use the sample first." | No file was selected. | Choose a file or click **Use sample**. |
| "Operation cancelled" | **Cancel** was clicked. | Run the resize again. |
| "Operation timed out; worker terminated" | The job took longer than 60 seconds. | Try a smaller image or size. |

When an error has a byte position, the page adds "(at byte N)" to the message.

## Privacy and offline use

The image is read and resized in a Web Worker on your device; it is never uploaded. The server only delivers static files, and the tool makes no requests with your data, uses no cookies or analytics and loads nothing from third-party sites. Nothing is stored. The page and its WASM module are fetched from the server on first use; after that the module keeps working without a network until the page is closed, but reloading needs the server.

## Known limitations

- Exact size only: there is no "keep aspect ratio" option, so the image is distorted unless the width and height match the source ratio.
- Still images only: animated PNG or WebP may yield a single frame or be rejected.
- Metadata, ICC color profiles and EXIF orientation are not kept; EXIF rotation is not applied.
- Pixels are converted to 8-bit RGBA. JPEG output composites transparency over white.

## See also

- [Convert image](../image-convert/TOOL.md)
- [QR code generator](../qr-code/TOOL.md)
- [API reference: image module](../../docs/API.md#image020)
- [API reference: errors](../../docs/API.md#errors)
- [API reference: CLI exit codes](../../docs/API.md#cli-exit-codes)
