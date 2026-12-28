# API reference v0.1.0

The authoritative language-independent contracts are in each crate's `wit/world.wit`. Each world exports one named `api` interface and imports nothing. Rust guest bindings are generated from WIT at compilation. Jco and Wasmtime generate host bindings from the same shapes.

WIT types map to ordinary JS values: `list<u8>` → Uint8Array, string → string, u32/u8 → number, enum → string, records → objects with camelCase field names. A function returning WIT `result<T, string>` returns T on success and throws on error in Jco; in Rust it yields a nested runtime result and guest result. The SDK converts worker errors into rejected promises.

## text@0.1.0

`analyze(input: string, top: u32) -> result<analysis, string>`

Input must be no more than 4 MiB UTF-8. `top` can be 0..100. Analysis fields:
- bytes: UTF-8 encoded length
- scalars: Rust char count (Unicode scalar values, not UTF-16 code units)
- graphemes: extended Unicode grapheme clusters, including combined emoji
- words: Unicode word segmentation, excludes punctuation-only tokens
- lines: Rust str.lines semantics (CRLF and LF; empty input has 0 lines; final terminator doesn't add an empty line)
- uniqueWords: number of distinct NFC + lowercase word keys
- topWords: array of {word, count}, sorted by count descending then word ascending; deterministic lexical tie break
- No stemming, language-specific segmentation tuning, or full Unicode case folding. Counts are based on original input.

`normalize(input: string, form: "nfc" | "nfkc") -> result<string, string>`

NFC canonical composition; NFKC compatibility composition (may change characters such as full-width letters and ligatures). Both input and result are limited to 4 MiB UTF-8.

## inspect@0.1.0

`file(input: list<u8>) -> result<file-info, string>`

Up to 64 MiB bytes. Returns:
- bytes: input length (u32)
- kind, mime: detected kind and suggested MIME
- detection: signature, parsed, heuristic, unknown, or empty
- sha256: lowercase 64-character hexadecimal digest
- headerHex: up to first 32 bytes in space-delimited lowercase hex
- validUtf8: true if the entire buffer decodes as UTF-8 (does not imply text)
- details: list of name/value strings (header information is untrusted metadata)

Recognizes PNG, JPEG, GIF, WebP, RIFF WAVE, FLAC, Ogg, PDF, ZIP-family containers, gzip, ELF, core WASM/component signatures, ISO BMFF header, JSON, UTF-8-like text, unknown and empty. JSON parsing is attempted on text up to 4 MiB. ZIP-based document formats are deliberately not unpacked or identified more specifically. Signature detection does not validate checksums, parse full files, or establish that a file is safe. ISO BMFF (MP4/HEIF/MOV family) is intentionally not narrowed to a media kind. PNG/GIF width and height are only header hints.

## image@0.1.0

Supported source and target formats: png, jpeg, webp.

`probe(input: list<u8>) -> result<image-info, string>`
Returns width, height, format from the decoder header. No full pixel validation.

`convert(input: list<u8>, target: format, quality: u8) -> result<list<u8>, string>`
Decodes and re-encodes a still image. JPEG quality is 1..100 (ignored for PNG/WebP but must still be in range). PNG and WebP use lossless encoders; JPEG is lossy. The working pixel representation is 8-bit RGBA and JPEG composites transparency over white.

`resize(input: list<u8>, width: u32, height: u32, target: format, quality: u8) -> result<list<u8>, string>`
Resizes to exact output dimensions using triangle filtering; does not preserve aspect ratio unless matching requested dimensions. Encodes as above.

Limits: source buffer max 32 MiB, max 8,192 px per edge and 16 million pixels (source & target), 128 MiB decoder allocation request limit where the decoder supports it, 64 MiB post-encoding output limit. The output cap is checked after encoding and is not a strict peak memory cap. Browser workers use timeout/cancellation, not a hard guest heap quota. The CLI has a Wasmtime linear-memory limit per memory plus fuel limits.

Still image processing only. Animated PNG/WebP may yield a single decoded frame or be rejected by the codec. Metadata, ICC profiles, EXIF orientation and animation are not explicitly preserved; no automatic EXIF rotation, HDR or color-profile transforms. Conversion is not guaranteed to preserve exact appearance for color-managed or high-bit-depth inputs. Do not use for archival fidelity. This starter is not a production-hardened decoder service.

## Versioning

The package version and deployment folder are pinned to 0.1.0. The CLI has separate matching component version constants; the browser SDK reads `catalog.js`. An exported interface change requires coordinated WIT, host and guest updates, a new semver version and release path. Do not mutate a published immutable release.
