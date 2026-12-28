# Adding a fourth module

Example: a future `hash` or `archive` component.

1. Make a new crate under crates/<name>. Add it to the Cargo workspace and default-members. Prefer pure Rust dependencies with explicit feature flags and no WASI requirement.
2. Define its WIT contract (package toolkit:<name>@<version>, world <name>, export api: interface). Prefer typed records, enums, lists and results. Use strings only for human-readable errors; consider typed error variants when the API stabilizes.
3. Implement native, host-independent Rust functions. Keep the wit_bindgen module thin: convert types and delegate to the native implementation. Add unit tests for normal, empty, malformed and oversized inputs.
4. Add its version, operations and maximum input bytes in apps/sdk/catalog.js. Update SDK validation if the initial argument is a different type. `npm run build -- <name>` now builds and packages only that crate (the convention is package toolkit-<name>, crate output toolkit_<name>.wasm).
5. Add a WIT-generated host binding module to hosts/cli/src/main.rs, a subcommand, capped I/O and result mapping. Instantiate the component with the no-import linker and call the WIT export. Do not link the processing crate into the CLI.
6. Add a microapp: a folder `apps/<module>_<operation>/` with `index.html` and `app.js`, built on `apps/shared/ui.js` (`createTool`, `filePicker`), and link it from `apps/index.html`. Or build a separate SPA that points the SDK at the module repository. Lazy-load only when the user requests it.
7. Extend integration tests and CI. The current component smoke suite expects its original three modules; add cases for the new one. Validate WIT imports, native/WASM parity, generated package contents and CDN loading.
8. Keep module releases independent: update versions in the package, WIT, CLI component lookup and browser catalog. The CLI uses separate version constants for the three modules; update only the appropriate one.

## Streaming evolution

This starter intentionally uses contiguous buffers, good for small operations and simple WIT. For larger inputs the WASM canonical ABI may copy buffers; Web Workers prevent UI blocking but not memory duplication. Introduce a typed resource/session API (e.g. open, push-chunk, finish, read-output, close) for truly incremental jobs when the codec permits it. Or use a host-managed range-reader capability if random access is needed. Avoid passing host filesystem paths into guests. Set limits on total bytes, state, dimensions, chunk sizes and decompressed data.

For advanced audio/video, keep conversion separate from inspection. A specialized codec or FFmpeg-based backend may require its own build and license/compliance review. Do not turn the initial image component into a monolithic bundle.
