# Project Summary: geenii-toolkit

*Analysis date: 2026-12-28; updated after M1 on 2026-12-29*

## What it is

This is a local-first processing toolkit and a starter template for a Rust/WebAssembly project. It has eight independent Rust libraries:

- **text**: Unicode analysis and normalization.
- **inspect**: file-signature detection and SHA-256 hashing.
- **image**: PNG/JPEG/WebP probe, convert and resize.
- **hash**: SHA-256/SHA-512/BLAKE3 digests and verification (M1).
- **diff**: line/word comparison and unified diffs (M1).
- **encoding**: WHATWG character-encoding decode/encode/transcode (M1).
- **regex**: linear-time regular-expression find and replace (M1).
- **markdown**: Markdown analysis, safe HTML rendering (M1) and a table of contents with GitHub-style anchors (0.2.0).

Each library compiles into its own **WebAssembly Component** with a versioned WIT contract. Two hosts consume the same canonical components:

- a **native CLI** (`toolkit`), built on Wasmtime;
- nine **zero-framework browser microapps** that run Jco-transpiled bindings inside a Web Worker.

The main design rule is that all algorithms live in the guests. The hosts only handle I/O and call the WIT exports by name, so there is no second implementation in JS or in the CLI.

The official project name is **geenii-toolkit**. The UI brand, binary and crates use the short form `toolkit`.

## Size and composition

The table below is from the first analysis (before M1, about 1,700 hand-written lines). M1 added five crates, a module file per CLI subcommand, five microapps and their tests; see `docs/IMPLEMENTATION_STATUS.md` for current numbers.

| Area | Files | Lines |
|---|---|---|
| Rust guests (`crates/*/src`) | common, text, inspect, image | ~470 |
| Rust CLI host (`hosts/cli`) | `main.rs` | 193 |
| Browser microapps + SDK (`apps`) | launcher, 4 microapps, shared UI kit, sdk, catalog, worker | ~600 |
| Build/dev scripts (`scripts`) | build, serve, check-js | ~160 |
| Tests (`tests`) | host, components, cli | ~180 |
| Docs (`docs`, README) | README (users/admins), DEVELOPMENT, DOCKER-COMPOSE, API, DEPLOYMENT, EXTENDING, VALIDATION | ~400 |

## Architecture

```text
crates/{text,inspect,image}  (pure Rust, host-independent fns + thin wit_bindgen shim)
        │  cargo build --target wasm32-unknown-unknown   (no WASI)
        ▼
wasm-tools component new → validate → reject any WIT `import`
        ▼
dist/components/<mod>/<version>/<mod>.wasm + contract.wit      ← Wasmtime CLI
        │  jco transpile
        ▼
dist/web/modules/<mod>/<version>/{<mod>.js, *.core.wasm, *.d.ts, package.json}  ← Browser Worker
```

### Rust workspace

- **`toolkit-common`**: shared resource limits. Text input is capped at 4 MiB, inspect at 64 MiB, image at 32 MiB. Image output is capped at 64 MiB, with at most 8192 px per edge and 16 MP. The top-words count is capped at 100. It also provides the `check_bytes` and `check_dimensions` helpers.
- **`toolkit-text`**:
  - `analyze` returns byte, scalar, grapheme, word, line and unique-word counts, plus the top-N words (keys are NFC + lowercase, sorted deterministically).
  - `normalize` applies NFC or NFKC and caps the output size.
- **`toolkit-inspect`**: matches magic bytes for about 15 formats: PNG, JPEG, GIF, WebP, WAV, FLAC, Ogg, PDF, ZIP, gzip, ELF, core WASM vs. WASM component, and ISO-BMFF. It falls back to JSON parsing or text heuristics. It also reads header hints (PNG/GIF dimensions, ELF class) and returns the SHA-256 and a 32-byte hex header.
- **`toolkit-image`**:
  - Uses the `image` crate pinned to `=0.25.8`, with only the png/jpeg/webp features enabled.
  - Decoder limits are set, and pixels are normalized to RGBA8.
  - JPEG output composites alpha onto white. Resizing uses exact dimensions with a triangle filter.
- **`toolkit-cli`** (`hosts/cli`):
  - Uses Clap subcommands and generates Wasmtime `bindgen!` bindings from each crate's WIT. The processing crates are not linked into the binary.
  - Uses an empty `Linker` with no WASI, a 512 MiB store memory limit and a fuel budget of 5×10¹⁰.
  - Caps input reads, accepts `-` for stdin/stdout, and opens output files with create-new so it never overwrites.

### Browser side (`apps/`)

- **`sdk/catalog.js`**: the single source of module versions, operation names and byte limits. Both `build.mjs` and the SDK use it.
- **`sdk/sdk.js` (`Toolkit` class)**:
  - Creates one lazy worker per module and validates input type and size before posting.
  - Supports a timeout (60 s by default), `cancel` (which terminates the worker and rejects pending jobs), `dispose`, and status callbacks.
  - The worker factory can be swapped in, which is how the tests run.
- **`sdk/module-worker.js`**: dynamically `import()`s the versioned Jco entrypoint, caches it, and transfers `Uint8Array` results back.
- **`shared/`**: the UI kit (`ui.js` with `createTool` and `filePicker`, `image.js` with the sample image and result rendering) and `style.css`.
- **Microapps**: `text-analyze/`, `text-normalize/`, `image-convert/` and `image-resize/`, each a standalone `index.html` + `app.js` that uses one module. `index.html` at the root is a launcher. The `inspect` component has no browser microapp.

### Tooling

- **`scripts/build.mjs`**:
  - Builds each module separately (`pnpm build text`).
  - Stages output before replacing a release, and rejects components that import host capabilities.
  - Writes `contract.wit` and a per-module `package.json`, plus `dist/manifest.json` and `dist/web/modules/manifest.json` with SHA-256 hashes and sizes.
- **`Dockerfile` + `docker/`**: a multi-stage build (Rust, pinned wasm-tools, pnpm, Jco) whose final image is non-root nginx serving `dist/web` on port 8080 with a strict CSP.
- **`scripts/serve.mjs` / `scripts/static-server.mjs`**: a static dev server for `dist/web`, bound to loopback. It allows only GET/HEAD, guards against path traversal, sets `no-cache` and sends the nginx image's security headers (CSP included). The browser tests use the same server.
- **`scripts/metrics.mjs`** (`pnpm metrics`): artifact sizes, init/workload timings in Node, Chromium and the CLI, and peak memory → `dist/metrics.json`.
- **CI** (`.github/workflows/ci.yml`): on ubuntu, on the Rust version pinned in `rust-toolchain.toml` and a pinned wasm-tools, runs `check:js` → `test:host` → `cargo test` → `build` → `test:wasm` → CLI release build → `test:cli` → `test:browser` (Chromium + Firefox) → `metrics`, then uploads `dist`, the metrics and the binary.

## Current state (verified in this workspace, 2026-12-28)

The expansion plan's M0 baseline gate passes; full log and metrics are in `docs/IMPLEMENTATION_STATUS.md`.

| Check | Result |
|---|---|
| `pnpm check:js` | ✅ all files pass syntax checks |
| `pnpm test:host` (mocked workers) | ✅ 5/5 |
| `pnpm test:wasm` (real Jco output) | ✅ 5/5 |
| `cargo test` (default members) | ✅ 10/10 (common 2, text 3, inspect 2, image 3) |
| `pnpm test:cli` (real Wasmtime host) | ✅ 5/5 |
| `pnpm test:browser` (Chromium + Firefox) | ✅ 10/10 |
| Reproducible build (clean copy, other path) | ✅ identical hashes for all artifacts on the same machine; since M1, macOS vs Linux Docker builds match except one module's data layout |

After M1: host 9, wasm 10, CLI 11, browser 20 (Chromium + Firefox) tests, all passing.

Artifact sizes:

| Module | Canonical component | Browser core module |
|---|---|---|
| text | 254 KB | 253 KB |
| inspect | 81 KB | 80 KB |
| image | 797 KB | 796 KB |

(M0 sizes. Since M1 the core module's `name` section is stripped, about 10% smaller; current sizes for all eight modules are in `docs/IMPLEMENTATION_STATUS.md`.)

## Strengths

- **Clean separation.** Each crate has pure Rust functions plus a thin `#[cfg(wasm32)]` binding module. The functions are unit-testable natively, and the same bytes serve both CLI and browser.
- **Capability-free guests.** No WASI is used. The build fails if a component's WIT shows any import, and the CLI uses an empty linker.
- **Defense in depth on limits.** Limits are checked in three places: by the host (CLI read cap and SDK pre-check), by the guest (`check_bytes` and dimensions), and by the decoder (`image::Limits`). The CLI adds fuel and memory caps.
- **Careful UX details.** Output is never overwritten and partial writes are cleaned up. Worker timeouts and cancellation actually terminate the WASM. Only the requested module is downloaded.
- **Good documentation.** It covers semantics (for example, what "lines" and "scalars" mean), deployment (CORS, CSP, immutable caching) and how to extend the toolkit.

## Issues and gaps

1. **~~Stale docs~~ (resolved).** `docs/VALIDATION.md` now reflects the verified state.
2. **~~Package manager mismatch~~ (resolved).** CI, Docker and the README now use pnpm with `--frozen-lockfile`, pinned through `packageManager`. Rust (`rust-toolchain.toml`) and wasm-tools are pinned too.
3. **~~Version duplicated in four places~~ (mitigated in M1).** The version still appears in Cargo, each WIT `package`, the CLI module's `VERSION` and `catalog.js`, but `scripts/versions.mjs` makes the build and `test:host` fail when they disagree.
4. **The CLI has no tests in `cargo test`.** It is not in `default-members` and has no unit tests. It is covered only by `tests/cli.test.mjs`, which needs a release build first.
5. **Small correctness and robustness nits:**
   - `inspect` treats text containing control characters such as form feed or ESC as `unknown`. JSON detection is skipped for files over 4 MiB.
   - `image::decode` parses the header twice (once in `probe`, then again in `reader`).
   - `moduleURL` accepts `file:` URLs.
   - `serve.mjs` follows symlinks. This is a dev-only server.
   - The image `quality` argument must be valid even for PNG/WebP. This is documented, but surprising.
6. **Scaling.** Whole files are buffered with no streaming, and the WebP encoder is lossless only. The README's next steps already list streaming, typed errors, fuzzing and EXIF/color handling.
7. **Housekeeping.**
   - There is no linting or formatting step in CI (`check-js` is syntax-only; there is no `cargo fmt --check` or `clippy`).

## Suggested next steps

1. Continue with M2 of `expansion-plan.md` (M0 and M1 are done).
2. Add a version-consistency check: a script or test that compares the WIT package versions, the CLI constants and `catalog.js`.
3. Run `cargo fmt` once (5 files differ today), then add `cargo fmt --check` and `cargo clippy -D warnings` to CI (clippy is already clean). Consider adding fuzz targets for `inspect` and `image`.
