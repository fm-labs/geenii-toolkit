# Validation status

Milestones M0 (baseline) and M1 (hash, diff, encoding, regex, markdown) of the expansion plan have been executed: Rust native tests (clippy clean natively and on wasm32), WIT component generation and validation, Jco transpilation, real component tests in Node, Wasmtime CLI end-to-end tests including exit codes, and real-browser tests of all nine microapps in Chromium and Firefox under the production CSP. Clean builds on the same machine are byte-identical; a macOS build and the Linux Docker build match except for the layout of one module (`image`).

The run log (exact commands, tool versions, results, artifact sizes, baseline timings and open issues) is kept in [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md). CI repeats the same sequence on every push.

What the tests cover:

| Suite | Command | Runs |
| --- | --- | --- |
| Syntax | `pnpm check:js` | `node --check` on all handwritten JS |
| SDK host | `pnpm test:host` | Worker routing, lazy creation, cancel, timeout, argument validation, error transport, version agreement, byte-offset helpers — **mocked worker** |
| Native | `cargo test` | Rust algorithms and resource limits |
| Components | `pnpm test:wasm` | Real Jco output of each component in Node, exports vs catalog, structured errors |
| CLI | `pnpm test:cli` | Real Wasmtime host: JSON, text and binary stdout, stdin, errors, overwrite refusal, exit codes, `patch(1)` round trip |
| Browser | `pnpm test:browser` | Real microapps in headless browsers with the production CSP |

Not yet covered: fuzzing (the M1 modules have pathological-input tests, not fuzzers), Safari/WebKit, Windows, and measured memory of the WASM instance itself (the metrics record process peak RSS only). No fabricated WASM files, mocked runtime in the microapps, or prebuilt native executable are included in the repository.
