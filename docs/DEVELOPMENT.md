# Development guide

This guide is for people who build, test or extend geenii-toolkit. To run the toolkit, see the [README](../README.md) and [Deploying with Docker Compose](DOCKER-COMPOSE.md).

The repository is a source distribution: it contains implementation, contracts, hosts, tests, fixtures and build scripts, not compiled WASM, a native executable or installed dependencies. See [validation status](VALIDATION.md).

Related docs: [API contracts](API.md) · [Distribution and deployment](DEPLOYMENT.md) · [Adding a module](EXTENDING.md) · [Validation status](VALIDATION.md)

## Setup

Requirements: rustup (it installs the pinned Rust version from `rust-toolchain.toml`, currently 1.101.0, with the wasm32 target, on first use), Cargo, Node.js 22+ (a maintained LTS), pnpm (enable it with `corepack enable`; the version is pinned in `package.json`), and a native linker/toolchain for Cargo dependencies. These commands assume the project root and a Bash-like shell. Windows PowerShell equivalents work for the pnpm/Cargo commands; on Windows use `toolkit.exe` for direct execution.

Install the build tools (network access to crates.io and the npm registry is needed):

```sh
rustup toolchain install                 # exact version from rust-toolchain.toml
cargo install wasm-tools@1.264.0 --locked  # same version as CI and the Dockerfile
corepack enable
pnpm install --frozen-lockfile
pnpm exec playwright install chromium firefox   # only for pnpm test:browser / metrics
```

Build and package every stable module (the list comes from `apps/sdk/catalog.js`):

```sh
pnpm build
```

Build just some modules instead (no other guest needs to compile; already built modules in `dist/` are kept):

```sh
pnpm build text
# or: pnpm build image inspect
```

Before compiling, the build checks that each module's version agrees in the catalog, its WIT package, its Cargo manifest and its CLI module (`scripts/versions.mjs`), and that `rustc` has the wasm32 standard library. Builds are path-independent (`--remap-path-prefix`) and drop the core module's `name` section, so the same sources give the same files on any machine of the same kind; set `TOOLKIT_KEEP_NAMES=1` to keep Rust function names in stack traces while debugging.

> **Homebrew Rust:** `rust-toolchain.toml` only applies through rustup's `cargo`/`rustc`. If Homebrew's `rustc` comes first on `PATH` (`which rustc` shows `/opt/homebrew/bin/rustc`), the build stops with a message; put `~/.cargo/bin` first (`export PATH="$HOME/.cargo/bin:$PATH"`).

## Browser microapps (dev server)

```sh
pnpm dev
```

Open **http://127.0.0.1:4173/**. `scripts/serve.mjs` is a development server only; production uses the nginx image below. It sends the same security headers as the image (CSP included, read from `docker/security-headers.conf`), so CSP problems show up locally too.

At page load, a microapp fetches only its HTML/CSS/JS shell files. Submitting its form imports only that app's component and core WASM assets in a dedicated Web Worker. Successful imports stay cached in that worker until cancelled, disposed or the page closes. DevTools' Network tab shows this behavior. If you built only `text`, the image apps correctly show a module load error; they do not have a JS processing fallback. The `inspect` component has no browser microapp yet; use it from the CLI or the SDK.

## Docker image

The `Dockerfile` builds everything inside the image (Rust toolchain from `rust-toolchain.toml`, pinned wasm-tools, pnpm with the frozen lockfile, Jco). The final image is nginx running as a non-root user, serving only the static `dist/web` files; the Node dev server is not used.

```sh
docker build -t toolkit-web .
docker run --rm -p 8080:8080 toolkit-web
```

Open **http://localhost:8080/**. The container listens on port 8080 and has a `/healthz` endpoint (used by the image's `HEALTHCHECK`). The nginx configuration is in `docker/`: folder URLs serve `index.html`, `.wasm` is served as `application/wasm`, JS/CSS/JSON/WASM responses are gzipped, `/modules/` allows cross-origin loading, and every response carries a strict CSP (`script-src 'self' 'wasm-unsafe-eval'`) plus `nosniff`, `no-referrer` and COOP headers. Build arguments `NODE_VERSION`, `NGINX_IMAGE` and `WASM_TOOLS_VERSION` override the pinned versions; pnpm comes from `package.json` `packageManager`. To deploy the published image `fmlabs/geenii-toolkit` on a server, see [Deploying with Docker Compose](DOCKER-COMPOSE.md); publishing a multi-arch image is described [there too](DOCKER-COMPOSE.md#publishing-the-image).

## Native CLI

The CLI is a Rust Wasmtime host, not a second implementation of the algorithms. Build it once:

```sh
cargo build --release -p toolkit-cli
./target/release/toolkit --help
```

Try the included fixtures:

```sh
# Unicode analysis and normalization
./target/release/toolkit text analyze examples/sample.txt --top 10
./target/release/toolkit text normalize examples/sample.txt --form nfc
printf 'Ｆｉｅｌｄｋｉｔ ①\n' | ./target/release/toolkit text normalize - --form nfkc

# File signature + SHA-256 + header preview
./target/release/toolkit inspect file examples/sample.json
./target/release/toolkit inspect file examples/sample.png

# Image metadata, conversion and resize
mkdir -p out
./target/release/toolkit image info examples/sample.png
./target/release/toolkit image convert examples/sample.png --format webp -o out/sample.webp
./target/release/toolkit image resize examples/sample.png --width 32 --height 20 --format png -o out/thumbnail.png
./target/release/toolkit image convert examples/sample.png --format jpeg --quality 90 -o out/sample.jpg
./target/release/toolkit inspect file out/sample.webp

# Binary pipeline: no temporary file required
./target/release/toolkit image convert examples/sample.png --format webp -o - | ./target/release/toolkit inspect file -

# Checksums, diffs, encodings, regex, Markdown
./target/release/toolkit hash digest examples/sample.png -a sha256 -a blake3
./target/release/toolkit diff compare examples/sample.txt examples/sample.json --granularity line
./target/release/toolkit encoding transcode examples/sample.txt --from utf-8 --to utf-16le --write-bom -o out/sample-utf16.txt
./target/release/toolkit encoding bom out/sample-utf16.txt
./target/release/toolkit regex find examples/sample.txt -p '\p{Lu}\w+' --max-matches 5
./target/release/toolkit markdown html README.md -o out/readme.html
./target/release/toolkit markdown toc README.md --min-level 2 --json
```

Or run without manually locating the executable:

```sh
cargo run --release -p toolkit-cli -- text analyze examples/sample.txt
```

Each command reads only the needed component from `dist/components/<module>/<version>/<module>.wasm`. The current working directory defaults to the project root; override the root with `--components /path/to/components` or `TOOLKIT_COMPONENT_DIR`. The global flag wins.

On Bash/Zsh, add the built CLI to PATH for a session:

```sh
export PATH="$PWD/target/release:$PATH"
export TOOLKIT_COMPONENT_DIR="$PWD/dist/components"
toolkit text analyze examples/sample.txt
```

Analysis and inspection commands emit JSON. Normalize, `diff unified`, `regex replace`, `markdown html` and `markdown toc` (unless `--json`) emit text; convert, resize, `encoding decode|encode|transcode` write their result to `-o` (stdout by default for the text-like ones; image commands need `-o -` for stdout). Input `-` reads stdin. Output paths are create-new only: remove or rename an old output before rerunning a command. Errors and warnings go to stderr; exit codes are listed in [API.md](API.md#cli-exit-codes).

The CLI sources are split by module: `hosts/cli/src/host.rs` holds the exit-code policy, capped I/O helpers and component loading; `hosts/cli/src/modules/<module>.rs` holds that module's `VERSION`, WIT bindings, subcommands and output mapping.

## Architecture

```text
                      Rust native libraries
   text | inspect | image | hash | diff | encoding | regex | markdown
                              |
                     wit-bindgen + WIT API
                              |
              cargo build (wasm32-unknown-unknown)
                              |
                   wasm-tools component new
                              |
                versioned canonical .wasm component
                     /                       \
       Wasmtime host (CLI)            Jco transpile (build)
        filesystem + stdin         JavaScript + core .wasm
                                            |
                                    browser Web Worker
                                            |
                                   any frontend / SPA
```

The canonical component is built with `wasm32-unknown-unknown`, not WASI. Because the guests operate on byte buffers and strings, they require no OS capabilities. `wasm-tools component new` wraps the core module emitted by Rust into a Component Model binary (using the WIT metadata emitted by wit-bindgen). The build validates the resulting component and rejects unexpected host imports.

**A component is not a browser core WASM module.** Jco generates browser-compatible ESM bindings and one or more core WASM files from the canonical component. This is a derived artifact, not a second implementation. Wasmtime consumes the canonical component directly; browsers execute the generated core modules using the generated bindings. Do not fetch a canonical component with plain `WebAssembly.instantiateStreaming`.

## Project map

```text
crates/
  common/          shared resource limits, ToolkitError + ErrorCode, wit_error! macro
  text/ inspect/ image/ hash/ diff/ encoding/ regex/ markdown/
                   one crate per module: Rust algorithms + wit/world.wit
hosts/
  cli/src/         main.rs (Clap), host.rs (exit codes, I/O, loading), modules/<module>.rs
  mcp/             MCP server proof of concept (TypeScript, own pnpm lockfile; see MCP.md)
apps/
  index.html       launcher linking the microapps
  sdk/             reusable worker SDK: sdk.js, catalog.js (versions, operations, argument specs),
                   module-worker.js, errors.js (ToolkitError)
  shared/          shared UI kit (ui.js, image.js, text.js byte-offset helpers, encodings.js),
                   style.css, markdown-preview.css (sandboxed preview frame)
  text-analyze/ text-normalize/ text-diff/ text-markdown/ markdown-toc/ text-regex/
  encoding-convert/ hash-checksum/ image-convert/ image-resize/   microapps: index.html + app.js
scripts/
  build.mjs        individual guest builds + component packaging + Jco
  versions.mjs     version agreement check (catalog, WIT, Cargo, CLI)
  serve.mjs        pnpm dev: local static server
  static-server.mjs  static server (MIME types + production security headers), used by serve.mjs and browser tests
  metrics.mjs      baseline size/timing/memory report (dist/metrics.json)
  stage-mcp.mjs    npm tarballs for the MCP host and its modules (dist/npm)
  check-js.mjs     syntax checks
docker/
  nginx.conf       static server config for the Docker image
  security-headers.conf  CSP and other response headers
examples/          original sample text, JSON and transparent PNG
tests/             host unit tests; real WASM, CLI and browser (Playwright) smoke tests
docs/              contracts, deployment and extension guide
.github/workflows/  CI pipeline
dist/              generated artifacts (after building)
```

## Use the SDK from your own SPA

You do not need the bundled microapps. Copy or package the `apps/sdk/` folder (`sdk.js`, `catalog.js`, `module-worker.js`) into your app. Serve those three files from your app origin and use a static component repository or CDN. Without a `baseUrl`, the SDK loads modules from `../modules/` relative to `sdk.js`. The SDK calls WIT operations by name.

```js
import { Toolkit } from "./toolkit/sdk.js";

const kit = new Toolkit({
  baseUrl: "https://wasm.example.com/modules/",
  onStatus: (module, status) => console.log(module, status),
});

// Downloads ONLY text and its generated core WASM files:
const analysis = await kit.run("text", "analyze", ["Rust Rust WASM", 5]);

// In another SPA, only load the image module:
const bytes = new Uint8Array(await selectedFile.arrayBuffer());
const webp = await kit.run(
  "image", "convert", [bytes, "webp", 85], [bytes.buffer]
);
const url = URL.createObjectURL(new Blob([webp], { type: "image/webp" }));
// Use URL for a preview/download, then URL.revokeObjectURL(url).

// Optional: release a worker and its WASM memory.
kit.cancel("image"); // also cancels pending requests for image
kit.dispose();
```

Worker calls are asynchronous; WIT operations inside the WASM component are synchronous. If you include `bytes.buffer` in the transfer list, that buffer is detached on the sender; use a copy when retaining it. Host checks input limits before transferring, and Rust checks again.

See [deployment guide](DEPLOYMENT.md) for CDN, npm packages, separate apps and security.

## Tests

```sh
pnpm check:js         # syntax of all handwritten JS
pnpm test:host        # worker/loader tests; mocked workers, no Rust needed
cargo test            # native algorithm and limit unit tests
pnpm build            # real WIT component generation & validation
pnpm test:wasm        # real generated component functions in Node/Jco
cargo build --release -p toolkit-cli
pnpm test:cli         # real Wasmtime end-to-end CLI commands
pnpm test:browser     # real microapps in headless Chromium (Playwright)
TOOLKIT_BROWSERS=chromium,firefox pnpm test:browser
pnpm metrics          # sizes, init/workload timings, peak memory → dist/metrics.json
```

`test:browser` serves `dist/web` with the production security headers and checks, for every microapp: nothing loads before the first run, only that app's versioned module is fetched (with `application/wasm` / `text/javascript` MIME types), results render, guest errors are shown (with byte offsets where the module gives one), downloads are real files, every request is a same-origin GET, and no CSP violation or page error happens in the page or any frame. Text tools are tested with multi-byte input, so byte offsets mapped to JS strings are checked; the Markdown preview is checked to be a sandboxed frame without scripts or unsafe links. `test:wasm` also checks that every generated module exports exactly the catalog's operations.

The CI workflow runs the whole sequence on Linux (browser tests in Chromium and Firefox), then `pnpm metrics`, and uploads the distribution artifacts with `dist/metrics.json`. Current results and baseline numbers are in [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md).

## Next steps

1. Follow the expansion roadmap (`expansion-plan.md`); M0 (baseline) and M1 (text and file utilities) are done, see [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md).
2. Publish the component folders to a static module repository; test a separate SPA using the browser SDK pointing at that URL.
3. Add a module using the [extension checklist](EXTENDING.md).
4. Consider streaming APIs for large files, fuzz testing, and explicit orientation/color handling before production use.

## References

- [Component Model Book / Rust](https://component-model.bytecodealliance.org/language-support/rust.html)
- [Jco transpilation](https://bytecodealliance.github.io/jco/transpiling.html)
- [Jco WIT-to-JS representations](https://bytecodealliance.github.io/jco/advanced/wit-type-representations.html)
- [Wasmtime Component Model embedding](https://docs.rs/wasmtime/latest/wasmtime/component/)
- [wasm-tools](https://github.com/bytecodealliance/wasm-tools)
- [image crate](https://docs.rs/image/0.25.8/image/), [similar](https://docs.rs/similar/3/similar/), [encoding_rs](https://docs.rs/encoding_rs/0.8/encoding_rs/), [regex](https://docs.rs/regex/1/regex/), [pulldown-cmark](https://docs.rs/pulldown-cmark/0.13/pulldown_cmark/), [blake3](https://docs.rs/blake3/1/blake3/)
