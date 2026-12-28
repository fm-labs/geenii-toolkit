# Validation status

The full baseline (milestone M0 of the expansion plan) has been executed: Rust native tests, WIT component generation and validation, Jco transpilation, real component tests in Node, Wasmtime CLI end-to-end tests and real-browser tests in Chromium and Firefox. Two clean builds in different directories produced byte-identical components and browser assets.

The run log (exact commands, tool versions, results, artifact sizes, baseline timings and open issues) is kept in [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md). CI repeats the same sequence on every push.

What the tests cover:

| Suite | Command | Runs |
| --- | --- | --- |
| Syntax | `pnpm check:js` | `node --check` on all handwritten JS |
| SDK host | `pnpm test:host` | Worker routing, lazy creation, cancel, timeout, input checks — **mocked worker** |
| Native | `cargo test` | Rust algorithms and resource limits |
| Components | `pnpm test:wasm` | Real Jco output of each component in Node |
| CLI | `pnpm test:cli` | Real Wasmtime host: JSON and binary stdout, stdin, errors, overwrite refusal |
| Browser | `pnpm test:browser` | Real microapps in headless browsers with the production CSP |

Not yet covered: fuzzing, Safari/WebKit, Windows, and measured memory of the WASM instance itself (the metrics record process peak RSS only). No fabricated WASM files, mocked runtime in the microapps, or prebuilt native executable are included in the repository.
