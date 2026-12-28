# geenii-toolkit

A set of small, private browser tools for text and images. Analyze or normalize text, and convert or resize images, in any modern browser. All processing runs **in the visitor's browser** (WebAssembly), so files and text are never uploaded to the server.

## The tools

| Tool | Path | What it does |
|---|---|---|
| Analyze text | `/text-analyze/` | Counts bytes, characters, grapheme clusters, words and lines, and lists the most frequent words |
| Normalize text | `/text-normalize/` | Applies Unicode NFC or NFKC normalization, for example to turn full-width letters into ordinary ones |
| Convert image | `/image-convert/` | Converts between PNG, JPEG and WebP; JPEG quality is adjustable |
| Resize image | `/image-resize/` | Resizes an image to an exact width and height and saves it as PNG, JPEG or WebP |

The start page (`/`) links to all four. Each tool has sample input and can cancel a running job. The text tools take pasted text and let you copy the result; the image tools take a dropped or picked file and let you download the result.

### Limits

| | Limit |
|---|---|
| Text input | 4 MiB of UTF-8 text |
| Image input | 32 MiB file, up to 8,192 px per edge and 16 million pixels (source and result) |
| Image formats | PNG, JPEG, WebP; still images only |

Images are re-encoded as 8-bit RGBA. Metadata (EXIF, ICC color profiles) is not kept, EXIF orientation is not applied, and animated images are reduced to one frame or rejected. PNG and WebP output is lossless; JPEG output is lossy and fills transparency with white. Resizing does not keep the aspect ratio unless you enter matching dimensions. Full details are in the [API reference](docs/API.md).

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

The same processing modules are also available as a native command-line tool, `toolkit`, which additionally offers file inspection (file type detection, SHA-256, header preview). It is not shipped as a binary yet; build it from source as described in the [development guide](docs/DEVELOPMENT.md#native-cli). Examples:

```sh
toolkit text analyze notes.txt --top 10
toolkit text normalize notes.txt --form nfkc
toolkit inspect file download.bin
toolkit image info photo.jpg
toolkit image convert photo.png --format webp -o photo.webp
toolkit image resize photo.png --width 320 --height 200 --format jpeg --quality 85 -o thumb.jpg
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
