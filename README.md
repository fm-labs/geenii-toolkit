# geenii-toolkit

A set of small, private browser tools for text, files and images: analyze, compare, search and convert text, preview Markdown, fix character encodings, compute checksums, and convert or resize images, in any modern browser. All processing runs **in the visitor's browser** (WebAssembly), so files and text are never uploaded to the server.

## The tools

| Tool | Path | What it does |
|---|---|---|
| Analyze text | `/text-analyze/` | Counts bytes, characters, grapheme clusters, words and lines, and lists the most frequent words |
| Normalize text | `/text-normalize/` | Applies Unicode NFC or NFKC normalization, for example to turn full-width letters into ordinary ones |
| Convert image | `/image-convert/` | Converts between PNG, JPEG and WebP; JPEG quality is adjustable |
| Resize image | `/image-resize/` | Resizes an image to an exact width and height and saves it as PNG, JPEG or WebP |
| Compare texts | `/text-diff/` | Shows the differences between two texts line by line or word by word, or as a unified diff (patch) to download |
| Markdown preview | `/text-markdown/` | Renders Markdown safely (no scripts or raw HTML), shows the outline and finds links with missing references |
| Table of contents | `/markdown-toc/` | Builds a nested table of contents from a Markdown page's headings, with GitHub-style anchor links, ready to copy |
| Find & replace | `/text-regex/` | Searches text with regular expressions, highlights matches and capture groups, and replaces with `$1` / `${name}` |
| Convert encoding | `/encoding-convert/` | Reads a file saved in a legacy encoding (Windows-1252, Shift_JIS, UTF-16, …) and saves it as UTF-8 or another encoding |
| File checksum | `/hash-checksum/` | Computes SHA-256, SHA-512 and BLAKE3 checksums of a file and checks one against an expected value |
| File ⇄ Base64 | `/file-base64/` | Encodes any file as Base64 (standard or URL-safe, optional line breaks) or as a `data:` URL, and decodes Base64 or data URLs back into a file to download |
| Split PDF | `/pdf-split/` | Splits a PDF into one file per page, per page range (`1-3, 5, 8-`) or per group of N pages, each to download |
| Merge PDFs | `/pdf-merge/` | Merges several PDFs, or chosen pages of each (`1-3, 5`), into one file in the order you arrange them |
| Protect PDF | `/pdf-encrypt/` | Encrypts a PDF with a password (AES-256 or AES-128) and sets what readers may do (print, copy, edit, …) |
| Unlock PDF | `/pdf-decrypt/` | Removes a PDF's password (AES-256, AES-128 or RC4) and its print/copy/edit restrictions, given the password to open or the owner password |
| CSV viewer & converter | `/csv-convert/` | Shows a CSV/TSV file's columns, warnings (ragged rows, duplicate headers, formula-like cells) and a paginated table, and saves it as JSON, CSV or TSV (optional spreadsheet-safe export) |
| QR code generator | `/qr-code/` | Turns a link or text into a QR code (error correction level, size, margin, colors, transparent background) and saves it as PNG or SVG |

The start page (`/`) links to all of them. Each tool has sample input and can cancel a running job. Text tools let you copy the result; file tools take a dropped or picked file and let you download the result.

### Limits

| | Limit |
|---|---|
| Text input | 4 MiB of UTF-8 text (diff: both texts together) |
| Encoding conversion | 16 MiB file |
| Checksums | 64 MiB file |
| Base64 | 48 MiB file or Base64 text; 64 MiB result |
| CSV | 16 MiB UTF-8 file, 1,000,000 rows, 10,000 columns; 64 MiB result |
| QR code | 2,953 bytes of text at Low error correction (1,273 at High; more for digits or upper-case text); PNG up to 4,096 px per edge |
| PDF | 16 MiB file (unencrypted, except for decryption), 20,000 objects; up to 1,000 output files and 64 MiB of output per split; up to 100 files (64 MiB together) and 10,000 pages per merge; encryption passwords up to 127 UTF-8 bytes (AES-256) or 32 Latin-1 characters (AES-128) |
| Image input | 32 MiB file, up to 8,192 px per edge and 16 million pixels (source and result) |
| Image formats | PNG, JPEG, WebP; still images only |

Images are re-encoded as 8-bit RGBA. Metadata (EXIF, ICC color profiles) is not kept, EXIF orientation is not applied, and animated images are reduced to one frame or rejected. PNG and WebP output is lossless; JPEG output is lossy and fills transparency with white. Resizing does not keep the aspect ratio unless you enter matching dimensions.

Encodings are not guessed: you pick the source encoding (a byte-order mark is detected). Encoding names follow browsers, so "Latin-1" and "ASCII" mean Windows-1252. Regular expressions have no look-around or backreferences, but a pattern can never hang the page. Full details are in the [API reference](docs/API.md).

### Privacy

The server only delivers static files (HTML, JavaScript, CSS and WebAssembly). The tools make no requests with your data, use no cookies or analytics, and load nothing from third-party sites. A tool downloads its processing module the first time you run it; the module stays loaded until you close the page.

### Browser support

A current version of Chrome, Edge, Firefox or Safari with JavaScript, WebAssembly and module Web Workers enabled.

## Running the server

The toolkit is published as a Docker image, **`fmlabs/geenii-toolkit`**. It is a non-root nginx server on port `8080` that serves the tools and nothing else: no database, volumes or secrets.

Try it:

```sh
docker run --rm -p 8080:8080 fmlabs/geenii-toolkit:latest
```

Open **http://localhost:8080/**.

For a server, use Docker Compose. **[Deploying with Docker Compose](docs/DOCKER-COMPOSE.md)** covers:

- a quick start and a hardened production setup (pinned version, read-only container, resource limits, log rotation)
- HTTPS with Caddy, or notes for your own reverse proxy
- updates, rollbacks, logs and health checks
- verifying a deployment, customizing the nginx config, and troubleshooting

### Admin quick reference

| | |
|---|---|
| Container port | `8080` (HTTP; terminate TLS in a reverse proxy) |
| Health check | `GET /healthz` returns `200 ok`; the image has a built-in `HEALTHCHECK` |
| Runs as | uid `101`, not root; works with a read-only root filesystem plus a `/tmp` tmpfs |
| Resources | Static files only; 0.5 CPU and 128 MiB of memory are plenty |
| Security headers | Strict Content-Security-Policy (`script-src 'self' 'wasm-unsafe-eval'`), `nosniff`, `no-referrer`, COOP and Permissions-Policy on every response |
| Reverse proxy | Must pass through the CSP header and the `application/wasm` content type, and should serve the toolkit at the root of a (sub)domain |

The tools are static files, so you can also host the web build on any static host or CDN. See [Distribution and deployment](docs/DEPLOYMENT.md) for the required MIME types, caching and headers.

## Command-line tool

The same processing modules are also available as a native command-line tool, `toolkit`, which additionally offers file inspection (file type detection, SHA-256, header preview). Exit codes are script-friendly: 1 means a negative result (checksum mismatch, texts differ, no match), 4 means the input was rejected; see the [API reference](docs/API.md#cli-exit-codes). It is not shipped as a binary yet; build it from source as described in the [development guide](docs/DEVELOPMENT.md#native-cli). Examples:

```sh
toolkit text analyze notes.txt --top 10
toolkit text normalize notes.txt --form nfkc
toolkit inspect file download.bin
toolkit image info photo.jpg
toolkit image convert photo.png --format webp -o photo.webp
toolkit image resize photo.png --width 320 --height 200 --format jpeg --quality 85 -o thumb.jpg
toolkit hash digest release.tar.gz -a sha256 -a blake3 --format text
toolkit hash verify release.tar.gz -a sha256 --expected 9f86d081…
toolkit diff unified old.txt new.txt -U 3 > changes.patch
toolkit encoding transcode legacy.txt --from windows-1252 --to utf-8 -o fixed.txt
toolkit regex replace notes.txt -p '(\d{4})-(\d{2})-(\d{2})' -r '$3.$2.$1'
toolkit markdown analyze README.md
toolkit markdown html README.md -o readme.html
toolkit markdown toc README.md --max-level 3
toolkit base64 encode logo.png --wrap 76 -o logo.b64
toolkit base64 decode logo.b64 -o logo-copy.png
toolkit base64 data-url logo.png --media-type image/png
toolkit base64 parse-data-url url.txt -o image.png
toolkit csv inspect data.csv --delimiter ';'
toolkit csv to-json data.csv --pretty -o rows.json
toolkit csv convert data.csv --to-delimiter tab --formula-safe -o data.tsv
toolkit qr png --text "https://example.com/" --ec high -o link.png
toolkit qr svg url.txt --dark '#036' --light transparent -o link.svg
toolkit qr terminal --text "https://example.com/"
toolkit pdf page-count report.pdf
toolkit pdf split report.pdf --pages 1-3,4-,7 -d parts/
toolkit pdf split report.pdf --every 10 --prefix chapter
toolkit pdf merge cover.pdf report.pdf appendix.pdf --pages 3=1-2 -o full.pdf
TOOLKIT_PDF_USER_PASSWORD=secret toolkit pdf encrypt report.pdf --deny copy,modify -o protected.pdf
TOOLKIT_PDF_PASSWORD=secret toolkit pdf decrypt protected.pdf -o report-unlocked.pdf
```

Run `toolkit --help` for all commands and options.

## Documentation

| Document | For |
|---|---|
| [Deploying with Docker Compose](docs/DOCKER-COMPOSE.md) | Admins running the published image |
| [Distribution and deployment](docs/DEPLOYMENT.md) | Hosting the web build or modules on a static host, CDN or in another app |
| [API reference](docs/API.md) | Exact behavior, limits and formats of every operation |
| [Development guide](docs/DEVELOPMENT.md) | Building, testing, the architecture and using the SDK in your own app |
| [Adding a module](docs/EXTENDING.md) | Developers extending the toolkit |
| [Validation status](docs/VALIDATION.md) | What has been tested |
| [MCP server (proof of concept)](docs/MCP.md) | Using the modules from coding agents over the Model Context Protocol |
