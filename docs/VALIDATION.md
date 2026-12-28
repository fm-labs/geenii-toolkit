# Validation status

This is a source starter, not a compiled release.

Executed in the authoring workspace:
- Node syntax checks for the app, SDK, worker, scripts and tests.
- Five host/SDK tests using an explicit Worker test double (lazy creation, module reuse, message/transfer routing, errors, cancellation, timeout, input checks).
- TOML/JSON parsing, HTML ID/reference checks, PNG fixture chunk CRC checks, and structural ZIP validation.
- Static shell HTTP smoke test: HTML and JS MIME, missing file response (404), and rejected POST (405).
- Actual build script attempted: it stopped immediately with a clear missing-Cargo error.

Not executed here: Rust compilation, Rust native unit tests, WIT validation, WASM component generation, Jco transpilation, real WASM smoke tests, native Wasmtime CLI build and CLI smoke tests, or real browser/WASM execution. Cargo, rustup, wasm-tools and the installed Jco dependency were not available in this restricted environment. The build pipeline includes these checks for a development machine and CI.

Cargo.lock and pnpm-lock.yaml are now present. CI and the Docker build install JS dependencies with `pnpm install --frozen-lockfile`, using the pnpm version pinned in package.json `packageManager`. Build compatibility, codec behavior and performance are not yet empirically verified; use the integration tests to confirm before distributing.

No fabricated WASM files, mocked runtime in the demo, or native executable are included.
