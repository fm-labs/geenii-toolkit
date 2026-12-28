# Fieldkit — modular Rust / WebAssembly starter

A local-first processing toolkit. Three independent Rust libraries implement text analysis, file inspection and still-image processing. Each compiles into its own **WebAssembly component**, with a versioned WIT interface. A Wasmtime CLI and a zero-framework browser SPA consume the same canonical component release (the browser runs its Jco-transpiled core modules).

**This is a source distribution:** the ZIP contains implementation, contracts, hosts, tests, fixtures and build scripts, not compiled WASM, a native executable or installed dependencies. See [validation status](docs/VALIDATION.md).

## Quick start

Requirements: a current stable Rust installed with rustup, Cargo, Node.js 22+ (a maintained LTS), npm, and a native linker/toolchain for Cargo dependencies. These commands assume the project root and a Bash-like shell. Windows PowerShell equivalents work for the npm/Cargo commands; on Windows use `toolkit.exe` for direct execution.

Install the build tools (network access to crates.io/npm is needed):

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-tools --locked
npm install
```

Build and package all three independent components:

```sh
npm run build
```

Build just the text component instead (no other guest needs to compile):

```sh
npm run build -- text
# or: npm run build -- image inspect
```

### Browser demo

```sh
npm run dev
```

Open **http://127.0.0.1:4173**. The SPA includes the three tools, samples, file pickers/drop targets, module loading statuses, cancellation, copyable analysis and downloadable converted images.

At page load, it fetches only HTML/CSS/JS shell files. Click **Run text tool**, **Inspect file** or **Run image tool** to import only that selected component and its core WASM assets in a dedicated Web Worker. Successful imports stay cached in that worker until cancelled, disposed or the page closes. DevTools' Network tab shows this behavior. If you built only `text`, the other tools correctly show a module load error; they do not have a JS processing fallback.

### Native CLI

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
```

Or run without manually locating the executable:

```sh
cargo run --release -p toolkit-cli -- text analyze examples/sample.txt
```

Each command reads only the needed component from `dist/components/<module>/0.1.0/<module>.wasm`. The current working directory defaults to the project root; override the root with `--components /path/to/components` or `TOOLKIT_COMPONENT_DIR`. The global flag wins.

On Bash/Zsh, add the built CLI to PATH for a session:

```sh
export PATH="$PWD/target/release:$PATH"
export TOOLKIT_COMPONENT_DIR="$PWD/dist/components"
toolkit text analyze examples/sample.txt
```

Text analysis, file inspection and image info emit JSON. Normalize emits UTF-8 bytes without adding a newline. Convert and resize write binary data to the chosen path (use `-o -` for stdout). Input `-` reads stdin. Output paths are create-new only: remove or rename an old output before rerunning a command. Errors go to stderr with nonzero exit status.

## What's included

| Component | Available operations | Implementation |
|---|---|---|
| `text` | Analyze UTF-8 byte/scalar/grapheme/word/line counts, unique words and frequency; NFC/NFKC normalization | Unicode Segmentation and Unicode Normalization |
| `inspect` | Detect common signatures, SHA-256, first 32 bytes, UTF-8 validity, basic header hints | SHA-2, signature rules, bounded JSON parsing |
| `image` | Probe, convert and exact-size resize for PNG/JPEG/WebP | Pure Rust `image` crate, selected codecs only |

Read [API contracts and semantics](docs/API.md) for precise definitions, limits and formats.

## Architecture

```text
                      Rust native libraries
                      text | inspect | image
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
  common/          shared resource limits
  text/            Rust algorithms + wit/world.wit
  inspect/         Rust algorithms + wit/world.wit
  image/           Rust algorithms + wit/world.wit
hosts/
  cli/             Clap + Wasmtime WIT host bindings
apps/
  demo/            standalone SPA, module catalog, reusable worker SDK
scripts/
  build.mjs        individual guest builds + component packaging + Jco
  serve.mjs        local static HTTP server (WASM MIME type)
  check-js.mjs     syntax checks
examples/          original sample text, JSON and transparent PNG
tests/             host unit tests, real WASM and CLI smoke tests
docs/              contracts, deployment and extension guide
.github/workflows/  CI pipeline
dist/              generated artifacts (after building)
```

## Use from your own separate SPA

You do not need the demo UI. Copy or package `apps/demo/sdk.js`, `catalog.js` and `module-worker.js` together into your app. Serve those three files from your app origin and use a static component repository or CDN. The SDK calls WIT operations by name.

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

See [deployment guide](docs/DEPLOYMENT.md) for CDN, npm packages, separate apps and security.

## Tests

```sh
npm run check:js      # syntax of all handwritten JS
npm run test:host     # worker/loader tests; mocked workers, no Rust needed
cargo test            # native algorithm and limit unit tests
npm run build         # real WIT component generation & validation
npm run test:wasm     # real generated component functions in Node/Jco
cargo build --release -p toolkit-cli
npm run test:cli      # real Wasmtime end-to-end CLI commands
```

For manual browser testing, open the Network panel, run each tool, verify only its versioned assets download, check status, try cancellation and an invalid file, and confirm the image download opens. The CI workflow runs the automated test sequence on Linux and uploads distribution artifacts.

## Next steps

1. Build on a machine with Rust and network access. Run all WASM + CLI tests, inspect generated WIT, and commit generated Cargo.lock and package-lock.json before establishing a reproducible release pipeline.
2. Publish the component folders to a static module repository; test a separate SPA using the browser SDK pointing at that URL.
3. Add a module using the [extension checklist](docs/EXTENDING.md).
4. Consider streaming APIs for large files, richer typed errors, fuzz testing, and explicit orientation/color handling before production use.

## References

- [Component Model Book / Rust](https://component-model.bytecodealliance.org/language-support/rust.html)
- [Jco transpilation](https://bytecodealliance.github.io/jco/transpiling.html)
- [Jco WIT-to-JS representations](https://bytecodealliance.github.io/jco/advanced/wit-type-representations.html)
- [Wasmtime Component Model embedding](https://docs.rs/wasmtime/latest/wasmtime/component/)
- [wasm-tools](https://github.com/bytecodealliance/wasm-tools)
- [image crate](https://docs.rs/image/0.25.8/image/)
