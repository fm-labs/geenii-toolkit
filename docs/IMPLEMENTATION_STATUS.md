# Implementation status

Running work log for the expansion roadmap in `expansion-plan.md`. Newest milestone first. Each entry records what was done, the exact commands and their results, pinned versions, artifact sizes, test coverage, open problems and the next milestone.

---

## pdf@0.4.0: `pdf-decrypt` tool (2026-12-29)

New `decrypt` operation in `crates/pdf` (module bumped to 0.4.0, new release folder `pdf/0.4.0`; code in `crates/pdf/src/decrypt.rs`), CLI `toolkit pdf decrypt` and microapp `apps/pdf-decrypt/` ("Unlock PDF" on the start page). TODO item "Implement PDF decrypt tool".

- **Contract.** `decrypt(bytes, password) -> {bytes, method: aes256 | aes128 | rc4(bits), openedWith: no-password | user-password | owner-password, permissions}` (see docs/API.md). lopdf decrypts while loading (`LoadOptions.password`; it tries the empty user password first). Loading is now `parse(input, password)` in lib.rs; `load` (all other operations) still refuses anything encrypted. Which password matched is checked against an encryption dictionary rebuilt from lopdf's `EncryptionState` (`encode()`) in a probe document, because lopdf drops the original and would otherwise accept any password for files with an empty user password. Wrong non-empty password = `invalid-input`; `""` for a locked file = `encrypted`.
- **Gotcha.** lopdf's R3/R4 user-password check fills the unused half of the computed `/U` with `getrandom` bytes; in the wasm build that is the caller-seeded generator, which panicked (`unreachable` trap) for AES-128/RC4 files. `decrypt` seeds it with a constant for its duration (the bytes are never compared or written). Native tests could not catch this (OS randomness); `test:wasm` did.
- **Microapp.** "Use sample" encrypts the built-in one-page sample with the module itself (password "sample", copying withheld) and fills in the password, so no encrypted fixture is shipped. Output named `<name>-unlocked.pdf` (a `-protected` suffix is dropped).
- **Verified.** `cargo fmt`; `cargo clippy --workspace --all-targets -- -D warnings`; wasm32 clippy for `toolkit-pdf`; `cargo test -p toolkit-pdf` (20 tests, 4 new: AES-256/AES-128 round trips on flat and nested trees with user and owner password, reported method/role/permissions, bookmarks/info/ID kept, re-encryptable; empty user password, wrong password still refused, user-only = owner; RC4 40- and 128-bit; Unicode passwords on object-stream/xref-stream input with no stale streams in the output; every error path); `pnpm run build pdf`; `test:host` (9), `test:wasm` (14), `test:cli` (19), `test:browser` (36, Chromium and Firefox). Independent writer: a file encrypted by macOS PDFKit (AES-128 R4, every permission denied) decrypts with both its user and owner password, and PDFKit then reports the output as unencrypted, unlocked, 3 pages, copy and print allowed, text readable.
- **Not covered.** No RC4 case in `test:wasm`/browser (native unit tests only); no public-key security handler; no MCP tool for pdf; no metrics workload.

## pdf@0.3.0: `pdf-encrypt` tool (2026-12-29)

New `encrypt` operation in `crates/pdf` (module bumped to 0.3.0, new release folder `pdf/0.3.0`; code in `crates/pdf/src/encrypt.rs`), CLI `toolkit pdf encrypt` and microapp `apps/pdf-encrypt/` ("Protect PDF" on the start page). TODO item "Implement PDF encrypt tool"; "PDF decrypt tool" is next and should also go into this module (0.4.0).

- **Contract.** `encrypt(bytes, {userPassword, ownerPassword, cipher: aes256|aes128, permissions: {print, printHighQuality, modify, copy, annotate, fillForms, accessibility, assemble}}, entropy) -> bytes` (see docs/API.md). AES-256 = lopdf `EncryptionVersion::V5` (R6; PDF 1.7 + ADBE extension level 8 below 2.0); AES-128 = V4/AESV2 (R4; PDF >= 1.6). No RC4. Owner password defaults to the user password; both empty is `invalid-input`; passwords that would be silently truncated (AES-256 > 127 UTF-8 bytes, AES-128 > 32 chars) or are not printable Latin-1 for AES-128 are `invalid-input`.
- **Randomness.** Components may not import host capabilities, so the caller passes 32–1024 bytes of entropy (browser: `crypto.getRandomValues`; CLI: `getrandom` from the OS, new direct dependency of `toolkit-cli`). It seeds a SHA-256 counter-mode generator that supplies the file key and `/ID`, and — through getrandom's `custom` backend (`__getrandom_v03_custom`, wasm32 only) — lopdf's salts and AES IVs. `scripts/build.mjs` now passes `--cfg getrandom_backend="custom"` for pdf instead of `"unsupported"`. To lint the guest by hand: `RUSTFLAGS='--cfg getrandom_backend="custom"' cargo clippy --target wasm32-unknown-unknown -p toolkit-pdf -- -D warnings`. Component 1,027,005 bytes (was ≈977 KB), still no imports.
- **Other changes.** Workspace `clap` gains the `env` feature (`TOOLKIT_PDF_USER_PASSWORD` / `TOOLKIT_PDF_OWNER_PASSWORD`, values hidden in `--help`). `input[type=password]` styled like text inputs. pdf-split/pdf-merge footers now say pdf@0.3.0.
- **Verified.** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; wasm32 clippy for `toolkit-pdf`; `cargo test --workspace` (pdf: 16 tests, 5 new: AES-256/AES-128 round trips on flat and nested trees with user and owner passwords, wrong password refused, bookmarks/info kept, V/R values, version and extension level; empty user password, owner-only and user-only; `/P` bits; Unicode passwords on an object-stream/xref-stream input; generator determinism and unseeded refusal; every error path); `pnpm run build pdf`; `test:host` (9), `test:wasm` (14), `test:cli` (18), `test:browser` (17, Chromium and Firefox). Independent readers: macOS PDFKit opens AES-256 and AES-128 output with ASCII user and owner passwords, enforces print/copy restrictions for the user password and lifts them for the owner password, and opens the no-user-password variant directly; Firefox's pdf.js opens both ciphers with the non-ASCII password "pässwörd" and refuses a wrong one. PDFKit rejects non-ASCII passwords altogether (it cannot even write a PDF with one), which is a PDFKit limitation documented in API.md.
- **Not covered.** No metrics workload for encrypt; no MCP tool for pdf; no public-key (certificate) security handler; no decryption (next TODO item).

## qr@0.1.0: `qr-code` tool (2026-12-29)

New module `crates/qr` (`toolkit:qr@0.1.0`), CLI `toolkit qr info|svg|png|terminal` and microapp `apps/qr-code/` ("QR code generator" on the start page). TODO item "QR Code generator tool".

- **Contract.** `encode` (module matrix + version, segments, capacity), `svg`, `png` (see docs/API.md). Limits in `toolkit-common`: `QR_MAX_INPUT` 4 KiB (above the 2,953-byte version-40 capacity, so it only bounds work), `QR_MAX_SCALE` 64, `QR_MAX_QUIET_ZONE` 16, `QR_MAX_EDGE` 4,096 px (PNG). Catalog `maxBytes` 4096.
- **Dependencies.** `qrcode` 0.15 with `default-features = false, features = ["std"]` (no image/SVG/PIC/EPS renderers); `png` 0.18 (already in the lock through `image`) for 1-bit indexed output; `rqrr` 0.11 (no default features) as a dev-dependency only. Component 171 KiB, no imports.
- **Decisions.** Segmentation is done in the module with `qrcode`'s `Parser`/`Optimizer`, mapping Kanji segments to byte: `qrcode`'s own choice would encode UTF-8 such as "日本" in Kanji mode and readers would decode other characters (covered by a round-trip test). No ECI header (most generators omit it; readers detect UTF-8). Versions are tried from `minVersion` up, so a fixed minimum size is possible. SVG is one path of horizontal runs in module units; PNG is 1-bit indexed with `tRNS` only when a color is translucent. The CLI strips one trailing line break from file/stdin input (`echo … |`), not from `--text`. The microapp warns about margins under 4 modules, inverted colors and low contrast (WCAG ratio < 4), but still generates.
- **Verified.** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings` and wasm32 clippy for `toolkit-qr`; `cargo test --workspace` (qr: 8 tests; every generated symbol, in all four levels, Latin/emoji/Japanese/numeric/alphanumeric/mixed text, from the matrix and from decoded PNGs, is read back with the independent `rqrr` decoder; exact version-40 capacity per level; minimum version; SVG run sums; PNG palette/tRNS/odd scales; style validation and the edge limit); `pnpm run build` (all modules); `test:host` (9), `test:wasm` (14), `test:cli` (17), `test:browser` (16 per browser, Chromium and Firefox); `pnpm run metrics` (qr: 171 KiB component, 80 KiB brotli; PNG of a version-40 code ≈ 11 ms warm; `toolkit qr svg` 17 ms).
- **Not covered.** No MCP tool; no Micro QR, structured append, ECI or Kanji mode; no logo overlay; no QR decoding (reading codes from images).

## pdf@0.2.0: `pdf-merge` tool (2026-12-29)

New `merge` operation in `crates/pdf` (module bumped to 0.2.0, new release folder `pdf/0.2.0`), CLI `toolkit pdf merge` and microapp `apps/pdf-merge/` ("Merge PDFs" on the start page). Second and last item of the PDF TODO list.

- **Contract.** `merge(list<{bytes, pages}>) -> list<u8>`; `pages` reuses `split`'s range parser (empty = all pages; order and repeats honoured). New limits in `toolkit-common`: `PDF_MAX_MERGE_FILES` 100, `PDF_MAX_MERGE_INPUT` 64 MiB together, `PDF_MAX_MERGE_PAGES` 10,000, `PDF_MAX_MERGE_OBJECTS` 100,000; output at most `PDF_MAX_OUTPUT`. Errors from one input are prefixed `File N: `. Catalog `maxBytes` for pdf raised from 16 to 64 MiB (the whole merge call); `pdf-split` now checks the 16 MiB single-file limit itself before calling.
- **Decisions.** Inputs are loaded one at a time; each selected page is copied as a new page dictionary (so repeats work) with inherited `Resources`/`MediaBox`/`CropBox`/`Rotate` resolved onto it, under one flat page tree. Objects reachable from those pages are copied with new numbers; the source page tree, catalog and unselected pages are barriers (references become null), and references to selected pages map to their first copy. Catalog-level structures (outlines, names, AcroForm, structure tree) are not merged: combining them across documents needs name/field de-duplication that is out of scope. Version = highest input version; document info = first input's direct values.
- **CLI.** `--pages N=RANGES` (repeatable) instead of a per-file suffix syntax, so file names never need escaping. Output must not exist (checked before reading inputs).
- **Verified.** `cargo fmt`; `cargo clippy --workspace --all-targets -- -D warnings`; wasm32 clippy for `toolkit-pdf`; `cargo test -p toolkit-pdf` (11 tests; 4 new: order across flat and nested inputs with inherited resources and links remapped, selected/reordered/repeated pages with links to dropped pages nulled, highest version, errors naming the file and limits); `pnpm run build pdf` (component 977 KB, still no imports); `test:host` (9), `test:wasm` (12), `test:cli` (15), `test:browser` (14 per browser, Chromium and Firefox). A merge of `examples/sample.pdf` (pages 3,1 + all) opens in macOS PDFKit with 5 pages in the right order and the title intact.
- **Not covered.** No metrics workload for merge yet; no MCP tool for pdf.

## pdf@0.1.0: `pdf-split` tool (2026-12-29)

New module `crates/pdf` (`toolkit:pdf@0.1.0`), CLI `toolkit pdf page-count|split` and microapp `apps/pdf-split/` ("Split PDF" on the start page). First item of the PDF TODO list; `pdf-merge` (next item) should go into the same module as a new operation (version 0.2.0).

- **Contract.** `page-count(bytes)`, `split(bytes, ranges)` and `split-every(bytes, pages-per-part)` → `list<{firstPage, lastPage, bytes}>`. Limits in `toolkit-common` (from the plan's PDF row): `PDF_MAX_INPUT` 16 MiB, `PDF_MAX_OBJECTS` 20,000 (checked after loading), `PDF_MAX_STREAM` 64 MiB per object/xref stream while loading (lopdf's `max_decompressed_size`), `PDF_MAX_PARTS` 1,000, `PDF_MAX_OUTPUT` 64 MiB across all parts. Catalog `maxBytes` 16 MiB.
- **Dependency.** `lopdf = 0.48` with `default-features = false` (drops `rayon` and `chrono-clock`). Its non-optional `getrandom` 0.4 (used only to *write* encrypted files) does not compile for `wasm32-unknown-unknown` without a backend, so `scripts/build.mjs` adds `--cfg getrandom_backend="unsupported"` for pdf only (other components keep identical flags and bytes). The built component has no imports (the build checks this). Component 957 KB; Jco core 933 KiB. To lint the guest by hand: `RUSTFLAGS='--cfg getrandom_backend="unsupported"' cargo clippy --target wasm32-unknown-unknown -p toolkit-pdf -- -D warnings`.
- **Decisions.** A part is not "clone the document, delete the other pages" (that copies every stream once per part: 16 MiB × 1,000 parts). Instead each part copies only what is reachable from the catalog and document info, with the other parts' page objects as barriers, then rebuilds the page tree (`Kids`/`Count`, empty intermediate nodes removed, cycles and depth > 64 handled), prunes and renumbers. Outlines and the structure tree are dropped (they describe the whole document); references to excluded pages dangle (null per ISO 32000-1 7.3.10). Encrypted input is refused even when it opens with an empty password, so nothing is silently written out decrypted.
- **Verified.** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; clippy for `wasm32-unknown-unknown -p toolkit-pdf`; `cargo test -p toolkit-pdf` (7 tests: range syntax and offsets, flat and nested page trees with inherited resources, only kept content streams in each part, links not dragging other pages in, per-page and every-N, non-PDF/truncated/oversized, RC4-encrypted with and without a user password); `pnpm run build pdf`; `test:host` (9), `test:wasm` (12), `test:cli` (14), `test:browser` (13, Chromium and Firefox). Split outputs of `examples/sample.pdf` (new 3-page fixture) also open correctly in macOS PDFKit (page text and title intact). The same runs also cover base64, so its "not yet run" note below is resolved.
- **Metrics.** Node workload: split a generated 200-page PDF into 200 files, ≈6 ms warm, 16 ms first run, 61 MiB peak RSS. CLI workload: `pdf page-count`.
- **Not covered.** No MCP tool for pdf yet. No password support, no repair of broken files beyond lopdf's lenient loading, no bookmark rewriting for parts.

## csv@0.1.0: `csv-convert` tool (2026-12-29)

New module `crates/csv` (`toolkit:csv@0.1.0`, plan item M2.2 `data-csv`, named `csv` like the other modules) and microapp `apps/csv-convert/` ("CSV viewer & converter" on the start page).

- **Contract.** `inspect`, `preview(start, maxRows ≤ 500)`, `to-json`, `convert` (see docs/API.md). Limits in `toolkit-common`: `CSV_MAX_INPUT` 16 MiB, `CSV_MAX_OUTPUT` 64 MiB, `CSV_MAX_ROWS` 1,000,000 (the plan's starter policy says 100k rows for full transformations; 1M is still bounded by the 16 MiB input and 64 MiB output caps and lets ordinary large exports through), `CSV_MAX_COLUMNS` 10,000, `CSV_MAX_PREVIEW` 500.
- **Decisions.** `csv` 1.4 reads every record with `flexible(true)`; width strictness, header handling, UTF-8 validation (whole input up front, exact offset) and BOM handling are done by the module so errors carry record, line and byte offset. csv-core silently accepts an unclosed quote; the module replays the quoting rules over the last record to detect it. csv-core reports a record's position before skipped empty lines; the module steps over them. JSON is written by hand (no serde_json) to keep header order and bound output while writing. No dialect sniffing. Formula-safe export exempts plain decimal numbers so negative numbers stay numbers.
- **CLI.** `toolkit csv inspect|preview|to-json|convert`.
- **Microapp.** File or sample → summary, warnings, 50-row pages (Previous/Next re-query the guest; the bytes are kept, not transferred), and an optional JSON / CSV / CSV (semicolon) / TSV download. Missing cells of short rows are shaded.
- **Tests.** Rust unit tests (quoting, BOM, ragged rows, headers, invalid UTF-8, unclosed quotes, formula-safe, options, paging and line numbers, a 8 MiB single field, row/column/input/output limits); `tests/components.test.mjs`; `tests/cli.test.mjs`; `tests/browser.test.mjs` (launcher list, downloads, three pages, ragged-row error offset); metrics workload. All run and passing: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` (+ wasm32 for `toolkit-csv`), `cargo test --workspace`, `pnpm run test:host|test:wasm|test:cli|test:browser`, `pnpm run metrics` (csv: 112 KiB core wasm; toJson of 4 MiB ≈ 21 ms warm).
- **Not covered.** No MCP tool for csv yet (`csv_to_json` in mcp-implementation-plan.md); no schema-typed JSON values.

## base64@0.1.0: `file-base64` tool (2026-12-29)

New module `crates/base64` (`toolkit:base64@0.1.0`) and microapp `apps/file-base64/` ("File ⇄ Base64" on the start page). The next TODO item (`text-base64`) can reuse the same module: text is UTF-8 bytes to `encode` / from `decode`.

- **Contract.** `encode(bytes, {alphabet, padding, lineLength})`, `decode(text, {alphabet, padding, ignoreWhitespace})` → `{bytes, alphabet, padded, whitespace}`, `encode-data-url(bytes, media-type)`, `decode-data-url(text)` → `{mediaType, base64, bytes}`. Limits in `toolkit-common`: `BASE64_MAX_INPUT` 48 MiB, `BASE64_MAX_OUTPUT` 64 MiB (48 MiB encodes to exactly 64 MiB unwrapped); catalog `maxBytes` 48 MiB.
- **Decisions.** No codec dependency: a hand-written RFC 4648 codec reports the byte offset of every defect. `decode` is canonical (rejects non-zero trailing bits, inexact padding, mixed alphabets); `decode-data-url` follows WHATWG fetch (percent-decode, then forgiving base64) and is lenient on the same points, as browsers are. Media types for `encode-data-url` are restricted to RFC 2045 tokens (no quoted strings) so the result never needs escaping.
- **CLI.** `toolkit base64 encode|decode|data-url|parse-data-url`; decoded bytes go raw to `-o` (default stdout).
- **Microapp.** One page, two directions (radio): file → Base64 / Base64url / data URL with MIME or PEM line breaks; pasted text or a text file → file download (extension from the data URL's media type, else `.txt` for UTF-8 or `.bin`), with a UTF-8 preview and the first 64 bytes in hex. `filePicker` gained a `type` getter (the browser-reported MIME type).
- **Tests added.** Rust unit tests (RFC 4648 vectors, all 256 byte values × alphabets × padding, wrapping, offsets for every malformed case, option enforcement, data URLs, limits); `tests/components.test.mjs` (Node `Buffer` parity for base64/base64url, structured errors, PNG data-URL round trip); `tests/cli.test.mjs` (binary stdout round trip, data URLs, exit codes 2 and 4); `tests/browser.test.mjs` (launcher list, encode, data URL, decode download, UTF-8 error offsets); metrics workload.
- **Not yet run.** The session that wrote this could not execute `cargo` or `node`, so nothing above has been compiled or run yet. To verify: `cargo fmt --check`, `cargo clippy --workspace -- -D warnings` (also with `--target wasm32-unknown-unknown -p toolkit-base64`), `cargo test -p toolkit-base64`, `pnpm run build base64`, `cargo build --release -p toolkit-cli`, then `pnpm run check:js`, `test:host`, `test:wasm`, `test:cli` and `test:browser`. A second session (also without permission to run `cargo`/`node` scripts) reviewed the code by hand against the test expectations and fixed one wrong browser-test case (`"ééZm9v!"` cannot report `'!'`: the first `é` is the error); it is still uncompiled and untested.
- **Not covered.** ~~No MCP tool for base64 yet~~: done on 2026-12-29, see below.

## MCP proof of concept (2026-12-29)

Goal: check that the MCP design in `mcp-implementation-plan.md` works before adding more tools. Covers MCP-0 (real stdio server, real WASM call, handshake/list/call from a real client), plus the riskiest parts of MCP-1 (worker runtime, lazy loading, timeouts and cancellation, root-confined file reads) and MCP-2 (install from npm tarballs and run via `npx`, outside the checkout). Details and usage: `docs/MCP.md`.

- **Code.** `hosts/mcp/` (TypeScript: `index.ts`, `config.ts`, `catalog.ts`, `server.ts`, `runtime.ts`, `worker.ts`, `filesystem.ts`, `errors.ts`, `log.ts`) with its own `package.json` and pnpm lockfile, so the root lockfile, Docker build (`.dockerignore` excludes `hosts/mcp`) and web image are unchanged. `scripts/stage-mcp.mjs` packs the Jco output of text, markdown and hash as `@fm-labs/geenii-toolkit-<module>` tarballs plus the host (`dist/npm/`). Root scripts `mcp:stage`, `test:mcp`; CI runs them after the CLI tests.
- **Pinned.** `@modelcontextprotocol/server` 2.6.0, `@modelcontextprotocol/client` 2.6.0 (tests), zod 4.6.7, typescript 7.1.2, `@types/node` 22.20.8. The SDK requires Node ≥ 20; the host declares ≥ 22.
- **Tools.** `text_analyze`, `markdown_toc`, `file_hash` (only with `--root`), with zod input/output schemas and read-only annotations.
- **Findings.**
  - The plan's SDK assumptions hold: `McpServer`, `registerTool` with zod object schemas, and `serveStdio(factory)` exist as described.
  - The v2 SDK serves **two protocol eras**: 2025 `initialize`, and 2026-07-28 with version negotiation. The plan does not mention this. Both are tested.
  - Handlers get the cancellation signal as `ctx.mcpReq.signal`.
  - Schema failures become `isError` results ("Input validation error: …"), not protocol errors.
  - Jco output runs unchanged in Node worker threads: it reads the `.wasm` beside the JS with `fs`, so no fetch is needed.
  - npm resolves the host's pinned module dependencies from tarballs installed alongside it. npx prints its `npm notice` lines on stderr only, so stdout stays clean.
  - WIT `option` values arrive as `undefined` and must become `null` for JSON (`markdown_toc` `parent`). `list<u8>` digests must not be returned raw; the hex string is used instead.
- **Plan deviations.** Module versions are text@0.2.0, markdown@0.2.0 and hash@0.1.0, where the plan's examples still say 0.1.0. Package names keep the plan's placeholder scope. Modules are resolved only through installed packages: there is no option to load modules from a directory.
- **Tests** (`pnpm run test:mcp`, 6 tests, all pass). The tests install the tarballs in a fresh temporary directory and use the installed bin with the official client. They check:
  - flags, and stdout purity on a raw 2025 handshake;
  - both protocol eras;
  - `text_analyze` gives the same result as the direct Jco call;
  - lazy loading, seen in the per-module worker start log;
  - guest, host and schema errors;
  - path policy: traversal, absolute paths, a symlink escape, a sibling-prefix path, special files, the size cap, and no leak of absolute paths;
  - responsiveness while 48 MiB is hashed;
  - cancellation and timeout, each followed by a worker restart and recovery;
  - process exit on close.

  A deliberately broken cancel path (abort listener removed) made the suite fail, as intended. Root suites still pass: test:host 9, test:wasm 10, test:cli 12; check:js OK.
- **Measured** (macOS arm64, Node 26.15.1):
  - tarballs: text 122 KB, markdown 148 KB, hash 43 KB, host 8 KB;
  - installed: 22 MB, mostly the SDK (8.5 MB) and zod (8.1 MB);
  - connect ≈ 70 ms; `tools/list` ≈ 3 ms;
  - a module's first call: ≈ 19 ms (text), ≈ 10 ms (markdown);
  - warm `text_analyze` ≈ 0.3 ms.
- **Open.**
  - Remaining tools and modules.
  - Write tools (`--allow-write`, no-clobber output).
  - Idle worker eviction, and a cap on bytes in flight across modules.
  - MCP Inspector and a third-party agent run.
  - Publishing: scope, the `private` flag, provenance.
  - The plan's 0.1.0 module versions need updating.

## After M1 — markdown@0.2.0: table of contents (`markdown-toc`) (2026-12-29)

New operation `markdown.toc(input, {minLevel, maxLevel})` and a new microapp `apps/markdown-toc/` ("Table of contents" on the start page). Adding an export changes the WIT world, so markdown moved to **0.2.0** (`modules/markdown/0.2.0/`); `text-markdown/` uses the same module and now shows `markdown@0.2.0`.

- **Contract.** WIT has no recursive types, so the tree is a flat `list<toc-entry>` in document order with `depth` and `parent` (index of the nearest earlier entry with a lower level). Also returned: the tree as a nested Markdown link list, and `truncated` (2,000-entry cap). The result record is named `table-of-contents` because a record may not share the name `toc` with the function.
- **Anchors.** github-slugger rules, including its duplicate counter (`# a`, `# a-1`, `# a` → `a`, `a-1`, `a-2`). Headings outside the level range still reserve anchors so links match GitHub. Combining marks are kept using `unicode_normalization::char::is_combining_mark` (unicode-normalization is already a workspace dependency); Rust's `to_lowercase` / `is_alphanumeric` stand in for JS `toLowerCase` / `\p{L}\p{N}`. Image alt text is not part of the heading text (GitHub uses the rendered text content). Link text in the Markdown output has ASCII punctuation backslash-escaped.
- **CLI.** `toolkit markdown toc FILE [--min-level N] [--max-level N] [--json] [-o OUT]`: Markdown list by default, JSON entries with `--json`; levels outside 1–6 are a usage error (exit 2), min > max is `invalid-input` (exit 4).
- **Tests.** Rust: tree/anchors/Markdown on a mixed document (ATX, setext, code fence, duplicates, inline code, image, non-ASCII), level range, slugger counter, Devanagari and combining marks, invalid levels, the 2,000 cap, pathological inputs. Components (Node/Jco), CLI (Markdown and JSON output, exit codes 2 and 4), browser (tree, anchors, level change, range error) in Chromium and Firefox.
- **Results.** `rm -rf dist && pnpm run build` OK; clippy `-D warnings` clean natively and on wasm32; `cargo test --workspace` OK; check:js OK; test:host 9, test:wasm 10, test:cli 12, test:browser 22 (Chromium + Firefox) pass.
- **Size.** markdown.wasm 295.7 KiB → 335.7 KiB (343,781 B). About 15 KiB is the combining-mark table (measured by building without it); the rest is the TOC code and Unicode lowercase/alphanumeric tables.

## After M1 — text, inspect and image 0.2.0 with structured errors (2026-12-29)

The three starter modules now return `result<T, toolkit-error>` like the M1 modules. That changes their WIT contract, so each got a new version: **text@0.2.0, inspect@0.2.0, image@0.2.0** (new deployment folders `modules/<name>/0.2.0/`; 0.1.0 artifacts are not modified). The other five modules stay at 0.1.0.

- **Codes.** text: over 4 MiB in or out → `limit-exceeded`, `top` > 100 → `invalid-input`. inspect: over 64 MiB → `limit-exceeded`. image: unknown format or unsupported codec feature → `unsupported-format`, damaged/truncated data → `malformed-data`, size/dimension/output caps (including the decoder's own limits) → `limit-exceeded`, zero dimensions or bad quality → `invalid-input`, encoder failure → `internal-error`.
- **Code.** `toolkit-common`: `check_bytes` removed (use `check_input`), `check_dimensions` returns `ToolkitError`, new `unsupported_format`/`internal` helpers. The crates set `version = "0.2.0"` themselves instead of inheriting the workspace version. The CLI uses `guest_err!` for all modules (`rejected` removed); the catalog no longer has an `errors` field, since every module is structured. The SDK still accepts plain-string guest errors, for components built elsewhere.
- **Tests.** Native tests check codes (including a truncated PNG and NFKC expansion over the cap); `test:wasm` checks the payloads; `test:cli` checks `invalid-input` and `unsupported-format` messages with exit 4.
- **Results.** Clippy clean (native and wasm32); `cargo test`, host 9, wasm 10, CLI 11, browser 20 (Chromium + Firefox) all pass after a clean build. Sizes: text 240,483 B, inspect 68,864 B, image 696,447 B (components; about 0.9–1.5 KB more for the error record).

---

## M1 — Text, encoding and integrity tools: **done** (2026-12-29)

**Gate result:** five new modules (hash, diff, encoding, regex, markdown) work end to end: native Rust tests, real components in Node/Jco, the Wasmtime CLI, and a microapp each in Chromium and Firefox under the production CSP. Clippy is clean (`-D warnings`) natively and on `wasm32-unknown-unknown`.

Done as two parts, as recommended in the M0 evaluation: **M1a** shared plumbing plus `hash`, then **M1b** `diff`, `encoding`, `regex`, `markdown`.

### Shared plumbing (M1a)

| Area | Change |
| --- | --- |
| Catalog | `apps/sdk/catalog.js`: per-module `version`, `status`, `maxBytes`, `errors` (`string` or `structured`) and one argument spec per WIT parameter (`text`, `bytes`, `int(min,max)`, `bool`, `oneOf`, `record`, `list(max)`, `optional`). `validateArgs` checks count, types, ranges, enums, record fields (no unknown, depth ≤ 8), list sizes and total input bytes; the page **and** the worker run it. |
| Errors | `toolkit-error {code, message, offset}` record in every M1 world (no shared import, so worlds stay import-free). `crates/common`: `ErrorCode`, `ToolkitError` helpers, `wit_error!` conversion macro. SDK: `ToolkitError` with `kind`/`code`/`offset`/`module`/`operation` (`apps/sdk/errors.js`), passed through the worker. text/inspect/image kept string errors in M1 (moved to `toolkit-error` in 0.2.0 right after, see above). |
| Versions | `scripts/versions.mjs`: catalog, WIT package, Cargo version and CLI `VERSION` must agree; the build refuses otherwise and `test:host` checks it. |
| Build | Catalog-driven: no arguments builds every stable module, names build exactly those. Preflight: rustc must have the wasm32 std (catches Homebrew `rustc` ahead of rustup on `PATH`, which ignores `rust-toolchain.toml`). The Dockerfile checks every stable catalog module is in the image. |
| CLI | Split into `main.rs`, `host.rs` (exit codes, capped I/O, loading) and `modules/<module>.rs`. Exit codes: 0 ok, 1 negative result, 2 usage, 3 I/O, 4 input rejected, 5 component missing/mismatched, 6 component failure ([API.md](API.md#cli-exit-codes)). |
| Shared UI | `apps/shared/text.js` (`utf8Index`, `utf8Slicer`: UTF-8 byte offset → JS string index), `encodings.js`, `markdown-preview.css`; errors show "(at byte N)". |

### Modules

| Module | Crate (resolved) | Operations | Component | Microapp |
| --- | --- | --- | --- | --- |
| hash@0.1.0 | sha2 0.10.9, blake3 1.8.9 (`pure`) | digest, digest-many (1–3 algorithms in one pass), verify | 69.2 KiB | `hash-checksum/` |
| diff@0.1.0 | similar 3.3.0 (no default features) | compare (line/word runs with byte ranges), unified | 247.7 KiB | `text-diff/` |
| encoding@0.1.0 | encoding_rs 0.8.44 | decode, encode (incl. UTF-16 output), transcode, inspect-bom, list-encodings | 254.1 KiB | `encoding-convert/` |
| regex@0.1.0 | regex 1.13.2 (`std`, `unicode`; no `perf*`) | find, replace | 691.8 KiB | `text-regex/` |
| markdown@0.1.0 | pulldown-cmark 0.13.6 (`html` only) | analyze, to-html | 295.7 KiB | `text-markdown/` (since 0.2.0 also `toc`, 335.7 KiB, `markdown-toc/`) |

All components have no imports. Sizes are after the reproducibility change below, which also made text (234.0 KiB), inspect (66.4 KiB) and image (678.7 KiB) about 10% smaller than in M0.

### Decisions

- **Regex is its own module, not `text@0.2.0`.** Measured (wasm32, release, thin LTO): regex with all `perf` features 1,188 KB core / 252 KB brotli; with `perf-literal` 971 / 207 KB; with only `std` + `unicode` 776 / 167 KB. Adding that to `text` (248 KiB) would have tripled the text page's download for users who never search. Without the `perf` features, searches over 4 MiB take 100–200 ms instead of 10–50 ms, which is fine for a page tool; the size saving was preferred. The engine is linear-time: `(a+)+$` on 100,000 characters returns at once.
- **Markdown preview: sandboxed `srcdoc` frame, no CSP change.** The component never emits raw HTML (escaped or dropped as events, before the HTML writer), allows only relative, `#`, `http(s)`, `mailto` (links) and `data:image/png|gif|jpeg|webp` (images) URLs, enables no heading attributes and drops table alignment so the output has no `style` attributes. The page shows it in `<iframe sandbox="">` (no scripts, opaque origin), which also inherits the page CSP; the preview stylesheet is a normal same-origin file. The browser test asserts no CSP violation in any frame.
- **No clocks in guests.** Diff relies on `similar`'s heuristic Myers work limit (deterministic) instead of a deadline; never enable `similar`'s `wasm32_web_time`. Every module bounds work by input size, token counts, compiled-program size or output caps instead.
- **Encoding follows WHATWG.** Labels map like in browsers (`latin1`/`ascii` → windows-1252); no charset guessing, only BOM detection. UTF-16 output is implemented separately (encoding_rs has no UTF-16 encoder).
- **Plan deviations:** `markdown.analyze` takes no options and reports 1-based lines instead of byte ranges (plus undefined references, tasks and tables, which the plan did not list). `hash` offers sha256/sha512/blake3 (no SHA-1/MD5: integrity only). One generic `toolkit-error` replaces per-module error variants.

### Commands run and results (2026-12-29)

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo clippy --workspace --all-targets -- -D warnings                    # clean
cargo clippy --target wasm32-unknown-unknown -p toolkit-{hash,diff,encoding,regex,markdown} -- -D warnings  # clean
cargo test --workspace                                                   # all pass
rm -rf dist && pnpm run build                                            # 8 modules
cargo build --release -p toolkit-cli
pnpm run test:host      # 9 pass
pnpm run test:wasm      # 10 pass
pnpm run test:cli       # 11 pass (incl. a patch(1) round trip of diff output)
TOOLKIT_BROWSERS=chromium,firefox pnpm run test:browser   # 20 pass (10 per browser)
pnpm run metrics
```

### Metrics (Apple M-series, macOS, Node 26)

| Module | Browser JS+WASM brotli | Node workload (first / warm) | Peak RSS | CLI wall |
| --- | --- | --- | --- | --- |
| hash | 33.4 KiB | SHA-256 + BLAKE3 of 16 MiB: 48 / 44 ms | 83 MiB | 140 ms |
| diff | 73.5 KiB | line compare ≈1 MiB vs edited copy: 11 / 6 ms | 61 MiB | 38 ms |
| encoding | 135.3 KiB | decode ≈1 MiB windows-1252: 2.0 / 1.2 ms | 83 MiB | 32 ms |
| regex | 164.3 KiB | `(\p{L}+) (\p{L}+)` in ≈1 MiB: 73 / 64 ms | 66 MiB | 257 ms |
| markdown | 100.1 KiB | to-html ≈1 MiB: 29 / 14 ms | 118 MiB | 61 ms |

Worst cases measured in Node: diff of 100k shuffled lines ≈0.3 s, 99k × 99k words ≈0.85 s; markdown pathological inputs (deep `>` nesting, `[` / `*a ` / `[a](` runs) ≤ 0.4 s, and deep nesting hits the 16 MiB output cap instead of growing; regex 4 MiB scans ≤ 0.2 s.

### Reproducibility across build hosts (found during the M1 gate)

M0 proved identical output for two checkouts on the **same** machine. Comparing the macOS build with the Docker (Linux) build showed every module differed, and that the macOS components contained the builder's home directory (`/Users/<name>/.cargo/registry/...`, `/Users/<name>/.rustup/...` in panic locations). Fixed in `scripts/build.mjs`:

- wasm32 builds get `--remap-path-prefix` for `CARGO_HOME` (→ `/cargo`), the checkout (→ `/toolkit`) and the local `rust-src` sysroot (→ `/rustc/<commit>`), via `CARGO_ENCODED_RUSTFLAGS`. No local path is left in any module.
- The core module's `name` section is removed before `wasm-tools component new` (`wasm-tools strip --delete name`). It held Cargo's crate hashes, which depend on the build host. Traps now show `wasm-function[N]` instead of Rust function names; panic messages keep their text and file:line. `TOOLKIT_KEEP_NAMES=1 pnpm build` keeps the names.

Result: `docker build` (Linux arm64) and the macOS build produce identical files for 40 of 41 module files (all JS bindings and 7 of 8 core modules). `image.core.wasm` still differs: same code, but the linker orders some string constants differently (symbol order follows the host-dependent crate hashes); 8 bytes of padding differ. Builds on the same kind of host remain byte-identical. Making image identical too would need Cargo's `-C metadata` to ignore the host, which Cargo does not offer.

Docker image (`docker build -t geenii-toolkit:m1-check .`, local only): builds, its catalog check passes, `/healthz` answers, all new microapps and `markdown-preview.css` are served, `.wasm` as `application/wasm` with the CSP header.

### Open issues

- `cargo fmt --check` still differs in the older `crates/{common,text,inspect,image}/src/lib.rs` and `hosts/cli/src/main.rs`; new files are formatted. Reformat in its own commit, then gate fmt and clippy in CI.
- ~~text, inspect and image still return string errors.~~ Done after M1: they are now 0.2.0 with `toolkit-error` (see below).
- The CLI still compiles each component per run (30–260 ms); a compilation cache would help scripts that call it in loops.
- Safari/WebKit not tested.

### Next milestone

M2 (JSON, CSV, XML with bounded operations). The M1 recipe is written down in [EXTENDING.md](EXTENDING.md).

---

## M0 — Baseline audit and release gate: **done** (2026-12-28)

**Gate result:** all baseline suites pass on the pinned toolchain, and a clean copy of the repository reproduces every canonical component and browser asset byte for byte.

### Environment and pinned tools

| Tool | Version | Pinned in |
| --- | --- | --- |
| Rust / Cargo | 1.101.0 (`4fe83d837`) with `wasm32-unknown-unknown`, rustfmt, clippy | `rust-toolchain.toml` (was `stable`) |
| wasm-tools | 1.264.0 | `ci.yml` `WASM_TOOLS_VERSION`, `Dockerfile` `WASM_TOOLS_VERSION` (CI previously ran an unversioned `cargo install`) |
| Jco | 1.44.0 | `package.json` (exact) + `pnpm-lock.yaml` |
| Playwright | 1.66.1 (Chromium 161.0.8219.4, Firefox 162.0.1) | `package.json` (exact); browser builds follow the package version |
| pnpm | 12.30.1 | `package.json` `packageManager` |
| Node | 26.15.1 locally; CI 22; Docker build 24 | `engines` is `>=22` |
| Native linker | Apple clang (aarch64-apple-darwin); CI uses ubuntu-latest | — |

Resolved Rust dependencies (`Cargo.lock`): wasmtime 38.0.4 (`component-model`), wit-bindgen 0.46.0, image 0.25.8 (`png`, `jpeg`, `webp`, no default features), unicode-segmentation 1.14.0, unicode-normalization 0.1.26, sha2 0.10.9, clap 4.6.10. Both lockfiles are committed; CI and Docker use `pnpm install --frozen-lockfile`.

### Plan steps

| M0 step | Result |
| --- | --- |
| 1. Workspace inspection, tool versions, linker/target | Members: `common`, `text`, `inspect`, `image`, `hosts/cli`. Versions above. |
| 2. Lockfiles and tool pinning | `Cargo.lock` + `pnpm-lock.yaml` committed (the plan's `package-lock.json` became `pnpm-lock.yaml`). Rust and wasm-tools now pinned. |
| 3. Build and run the 3 modules; real browser test | All build and run. New `tests/browser.test.mjs` (Playwright) replaces "mock worker only". |
| 4. No host imports; WIT; generated ESM | `build.mjs` rejects any import in the generated WIT; confirmed none for all 3. New test asserts each generated `api` exports exactly the catalog's operations (`text`: analyze, normalize; `inspect`: file; `image`: probe, convert, resize). |
| 5. Baseline metrics | New `pnpm metrics` (`scripts/metrics.mjs` → `dist/metrics.json`); numbers below. |
| 6. CLI operations, UI flows, lazy import, errors, cancel, binary stdout | CLI tests extended (binary stdout `-o -`, missing input, missing component dir); browser tests cover all four microapps, lazy loading, errors, cancel + retry and downloads. |

### Commands run and results

```sh
rm -rf dist target/wasm32-unknown-unknown
pnpm install --frozen-lockfile
pnpm run check:js                       # OK (15 files)
pnpm run test:host                      # 5/5 pass (mocked worker)
cargo test                              # 10/10 pass (common 2, text 3, inspect 2, image 3)
pnpm run build                          # OK, 3 components validated, no imports
pnpm run test:wasm                      # 5/5 pass (real Jco output)
cargo build --release -p toolkit-cli    # OK
pnpm run test:cli                       # 5/5 pass (real Wasmtime host)
TOOLKIT_BROWSERS=chromium,firefox pnpm run test:browser   # 10/10 pass (5 per browser)
pnpm run metrics                        # OK, dist/metrics.json
cargo clippy --workspace                # no warnings
cargo clippy --target wasm32-unknown-unknown -p toolkit-text -p toolkit-inspect -p toolkit-image   # no warnings
cargo fmt --check                       # differences in 5 files, see open issues
```

**Reproducibility:** copied the tracked files to a separate directory, ran `pnpm install --frozen-lockfile && pnpm run build` there, and compared `dist/manifest.json` (sizes and SHA-256 of every component and browser file). The two were identical, so the output also does not depend on the checkout path.

### Artifacts (0.1.0)

| Module | Canonical component | SHA-256 |
| --- | --- | --- |
| text | 254,153 B | `e6a40a7519f7263c6092646a5245d7fff5bca9f3a92d87773743140605763235` |
| inspect | 80,706 B | `8d5d7b98516e5894c6e0d4f7cf70434329bfdf3eb2a446de497ea70031664ba4` |
| image | 796,913 B | `41d313959b143bfe26bbbb0c2fa41e21581bb44d5ad60e148221c2001441dc32` |

These hashes hold for Rust 1.101.0 + wasm-tools 1.264.0 + Jco 1.44.0. An earlier build with an unpinned toolchain produced different bytes, so any toolchain change is expected to change hashes.

### Baseline metrics

Apple M4 Max, 16 CPUs, 48 GiB, macOS (darwin/arm64), Node 26.15.1. Numbers are only comparable with runs on the same machine.

| Module | Component | Browser JS+WASM (raw / gzip / brotli) | Node init | Node workload (first / warm median of 5) | Peak RSS |
| --- | --- | --- | --- | --- | --- |
| text | 248.1 KiB | 299.5 / 120.2 / 94.4 KiB | 1.6 ms | analyze ≈1 MiB text, top 10: 46 / 27.1 ms | 58 MiB |
| inspect | 78.7 KiB | 129.1 / 41.1 / 35.0 KiB | 1.5 ms | file() on 16 MiB: 239.2 / 31.1 ms | 82 MiB |
| image | 777.8 KiB | 831.9 / 270.2 / 211.9 KiB | 2.4 ms | 1920×1080 PNG → JPEG q85: 50.8 / 35.2 ms | 87 MiB |

Browser (Chromium 161, headless), time from form submit to rendered result:

| Page | Workload | Cold (fetch + compile + run) | Warm median |
| --- | --- | --- | --- |
| text-analyze | sample text | 9.4 ms | 2.5 ms |
| image-convert | 640×360 sample PNG → JPEG | 30.9 ms | 4.9 ms |

CLI, wall clock per invocation (includes Cranelift compilation of the component):

| Command | Median of 3 |
| --- | --- |
| `toolkit text analyze` (≈1 MiB) | 110.9 ms |
| `toolkit inspect file` (16 MiB) | 93.8 ms |
| `toolkit image convert` (64×40 PNG → JPEG to stdout) | 64 ms |

"Peak RSS" is the whole Node process; the WASM instance's own linear-memory peak is not measured yet.

**Proposed budgets for review** (not enforced yet): flag any change that grows a module's brotli browser bytes by more than 10%, or warm workload time by more than 25% on the same machine. Agree on the thresholds before M1 adds modules.

### Changes made in M0

- `rust-toolchain.toml`: `stable` → `1.101.0`.
- `.github/workflows/ci.yml`: the toolchain comes from `rust-toolchain.toml` (`rustup toolchain install`); prebuilt, pinned wasm-tools; Playwright Chromium + Firefox and `pnpm run test:browser`; `pnpm run metrics`; `dist/metrics.json` uploaded with the artifacts.
- `scripts/static-server.mjs` (new): static server shared by `pnpm dev` and the browser tests. It sends the nginx image's security headers, parsed from `docker/security-headers.conf`, so CSP is enforced in development and tests too. `scripts/serve.mjs` now uses it.
- `tests/browser.test.mjs` (new), `scripts/metrics.mjs` (new), `package.json` scripts `test:browser` and `metrics`, dev dependency `playwright@1.66.1`.
- `tests/cli.test.mjs`: binary stdout and failure-path tests. `tests/components.test.mjs`: export/catalog parity test.
- CLI and test messages now say `pnpm run build <module>` instead of `npm run build -- <module>`.
- `docs/DEVELOPMENT.md`, `docs/VALIDATION.md` updated; `expansion-plan.md` updated for pnpm and the microapp layout.

### Findings

- **Firefox opens WebP downloads with its built-in viewer by default.** It saves the file and then opens the saved copy. This is browser behavior, not an app bug; the browser test accepts either a download event or the saved `file://` popup.
- **The CSP blocks `fetch()` of `blob:` URLs** (`connect-src 'self'`). This is correct; microapps only use blob URLs for `<img>` and download links.
- **The CLI compiles the component on every run** (60–110 ms of overhead). Consider Wasmtime's compilation cache or precompiled `.cwasm` files once there are more modules.

### Open issues (not blocking M0)

- `cargo fmt --check` reports differences in `crates/{common,text,inspect,image}/src/lib.rs` and `hosts/cli/src/main.rs`. This is older code; reformat in its own commit and then add `cargo fmt --check` and `cargo clippy -- -D warnings` to CI.
- Node versions differ: CI 22, Docker build 24, local 26. Pick one LTS for CI and Docker.
- WebKit/Safari, Windows and Linux arm64 were not tested locally (CI covers Linux x86_64).
- The Docker image was not rebuilt in this session. The new `playwright` dev dependency is installed in the build stage (package only, no browsers), which is harmless but adds install time.
- ~~No CLI exit-code policy yet.~~ Done in M1.
- ~~Module versions are defined twice.~~ Still in several places, but checked by `scripts/versions.mjs` since M1.

### Next milestone

M1, split as recommended in the M0/M1 evaluation:

- **M1a:** catalog with per-operation schemas and release status; SDK validation of all arguments; structured errors passed through the worker; CLI split into per-module files with a documented exit-code policy; then `hash` end to end with its own microapp.
- **M1b:** `diff`, `encoding`, regex (decide first between a separate `regex` module and `text@0.2.0`, after measuring its size), then `markdown` (decide the preview rendering and any CSP change first).

## MCP tools for base64 (2026-12-29)

`hosts/mcp` now allowlists `base64@0.1.0` (`@fm-labs/geenii-toolkit-base64`, staged by `scripts/stage-mcp.mjs` like the others) and offers six tools from `hosts/mcp/src/tools/base64.ts`: `base64_encode`, `base64_decode`, `data_url_encode`, `data_url_decode`, and, with `--root`, `file_base64_encode` and `file_data_url`. See `docs/MCP.md` for arguments and results.

- **Decisions.** Inline inputs can be UTF-8 text or hex; decoded bytes come back as text when printable UTF-8, otherwise hex (`output` overrides). Host limits are 4 MiB inline and 3 MiB per file (well under the module's 48 MiB) because results land in a model's context. `file_data_url` guesses the media type from a small extension table.
- **Verified.** `pnpm run build base64`, `pnpm run test:mcp` (7 e2e tests, including a new base64 test against the installed tarballs), `pnpm run check:js`.
