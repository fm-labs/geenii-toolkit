# API reference

The authoritative language-independent contracts are in each crate's `wit/world.wit`. Each world exports one named `api` interface and imports nothing. Rust guest bindings are generated from WIT at compilation. Jco and Wasmtime generate host bindings from the same shapes.

WIT types map to ordinary JS values: `list<u8>` → Uint8Array, string → string, u32/u8 → number, enum → string, records → objects with camelCase field names. A function returning WIT `result<T, E>` returns T on success and throws on error in Jco (the thrown error's `payload` is E); `option<T>` is `undefined` when absent. In Rust it yields a nested runtime result and guest result.

Modules: [text](#text020), [inspect](#inspect020), [image](#image020), [hash](#hash010), [diff](#diff010), [encoding](#encoding010), [regex](#regex010), [markdown](#markdown020). Also: [errors](#errors), [CLI exit codes](#cli-exit-codes), [versioning](#versioning).

## Errors

The SDK rejects every failed call with a `ToolkitError` (exported by `apps/sdk/sdk.js`):

| Field | Meaning |
|---|---|
| `kind` | `argument` (rejected by the SDK before the worker), `load` (module could not be fetched or compiled), `guest` (the module refused the input), `trap` (the module crashed), `timeout`, `cancelled`, `worker` |
| `code` | For `guest` errors: `invalid-input`, `unsupported-format`, `unsupported-operation`, `limit-exceeded`, `malformed-data`, `integrity-error`, `encrypted`, `not-found` or `internal-error` |
| `offset` | When the error has a position: a UTF-8 **byte** offset into the text or bytes argument it concerns (use `utf8Index` in `apps/shared/text.js` to map it to a JS string index) |
| `module`, `operation` | Where it happened |

Every operation returns the WIT record `toolkit-error {code, message, offset}` on failure (text, inspect and image since 0.2.0; 0.1.0 returned a plain message string). Every argument is checked against `catalog.js` (types, ranges, enums, record fields, total input bytes) in the page and again in the worker.

Offsets and ranges in results (diff runs, regex matches, Markdown references) are likewise UTF-8 byte offsets, never UTF-16 indexes.

## text@0.2.0

`analyze(input: string, top: u32) -> result<analysis, toolkit-error>`

Input must be no more than 4 MiB UTF-8. `top` can be 0..100. Analysis fields:
- bytes: UTF-8 encoded length
- scalars: Rust char count (Unicode scalar values, not UTF-16 code units)
- graphemes: extended Unicode grapheme clusters, including combined emoji
- words: Unicode word segmentation, excludes punctuation-only tokens
- lines: Rust str.lines semantics (CRLF and LF; empty input has 0 lines; final terminator doesn't add an empty line)
- uniqueWords: number of distinct NFC + lowercase word keys
- topWords: array of {word, count}, sorted by count descending then word ascending; deterministic lexical tie break
- No stemming, language-specific segmentation tuning, or full Unicode case folding. Counts are based on original input.

`normalize(input: string, form: "nfc" | "nfkc") -> result<string, toolkit-error>`

NFC canonical composition; NFKC compatibility composition (may change characters such as full-width letters and ligatures). Both input and result are limited to 4 MiB UTF-8.

Errors: input or normalized output over 4 MiB → `limit-exceeded`; `top` over 100 → `invalid-input`.

## inspect@0.2.0

`file(input: list<u8>) -> result<file-info, toolkit-error>`

Up to 64 MiB bytes. Returns:
- bytes: input length (u32)
- kind, mime: detected kind and suggested MIME
- detection: signature, parsed, heuristic, unknown, or empty
- sha256: lowercase 64-character hexadecimal digest
- headerHex: up to first 32 bytes in space-delimited lowercase hex
- validUtf8: true if the entire buffer decodes as UTF-8 (does not imply text)
- details: list of name/value strings (header information is untrusted metadata)

Recognizes PNG, JPEG, GIF, WebP, RIFF WAVE, FLAC, Ogg, PDF, ZIP-family containers, gzip, ELF, core WASM/component signatures, ISO BMFF header, JSON, UTF-8-like text, unknown and empty. JSON parsing is attempted on text up to 4 MiB. ZIP-based document formats are deliberately not unpacked or identified more specifically. Signature detection does not validate checksums, parse full files, or establish that a file is safe. ISO BMFF (MP4/HEIF/MOV family) is intentionally not narrowed to a media kind. PNG/GIF width and height are only header hints.

Errors: input over 64 MiB → `limit-exceeded`. Any other input, including empty or unrecognized data, is a result, not an error.

## image@0.2.0

Supported source and target formats: png, jpeg, webp.

`probe(input: list<u8>) -> result<image-info, toolkit-error>`
Returns width, height, format from the decoder header. No full pixel validation.

`convert(input: list<u8>, target: format, quality: u8) -> result<list<u8>, toolkit-error>`
Decodes and re-encodes a still image. JPEG quality is 1..100 (ignored for PNG/WebP but must still be in range). PNG and WebP use lossless encoders; JPEG is lossy. The working pixel representation is 8-bit RGBA and JPEG composites transparency over white.

`resize(input: list<u8>, width: u32, height: u32, target: format, quality: u8) -> result<list<u8>, toolkit-error>`
Resizes to exact output dimensions using triangle filtering; does not preserve aspect ratio unless matching requested dimensions. Encodes as above.

Limits: source buffer max 32 MiB, max 8,192 px per edge and 16 million pixels (source & target), 128 MiB decoder allocation request limit where the decoder supports it, 64 MiB post-encoding output limit. The output cap is checked after encoding and is not a strict peak memory cap. Browser workers use timeout/cancellation, not a hard guest heap quota. The CLI has a Wasmtime linear-memory limit per memory plus fuel limits.

Still image processing only. Animated PNG/WebP may yield a single decoded frame or be rejected by the codec. Metadata, ICC profiles, EXIF orientation and animation are not explicitly preserved; no automatic EXIF rotation, HDR or color-profile transforms. Conversion is not guaranteed to preserve exact appearance for color-managed or high-bit-depth inputs. Do not use for archival fidelity. This starter is not a production-hardened decoder service.

Errors: not PNG/JPEG/WebP, or a codec feature the decoder does not support → `unsupported-format`; damaged or truncated data → `malformed-data`; source over 32 MiB, dimensions over the caps or encoded output over 64 MiB → `limit-exceeded`; zero target dimensions or quality outside 1..100 → `invalid-input`.

## hash@0.1.0

Algorithms: `sha256`, `sha512`, `blake3` (32-byte output). Input at most 64 MiB.

`digest(input: list<u8>, algorithm) -> result<digest-result, toolkit-error>`
Returns `{algorithm, digest: Uint8Array, hex}` (lowercase hex).

`digest-many(input: list<u8>, algorithms: list<algorithm>) -> result<list<digest-result>, toolkit-error>`
1 to 3 distinct algorithms, computed in one pass over the input; results in request order. An empty or repeated list is `invalid-input`.

`verify(input: list<u8>, algorithm, expected-hex: string) -> result<verify-result, toolkit-error>`
Returns `{algorithm, matches, expectedHex, actualHex}`; `expectedHex` is normalized to lowercase. The expected value must be hex of exactly the algorithm's length (either case, no spaces or `0x`); otherwise `invalid-input` with the offset of the first bad character. A mismatch is a result (`matches: false`), not an error.

Checksums detect accidental changes. They only prove authenticity if the expected value comes from a trusted source; this module does no signatures or password hashing.

## diff@0.1.0

Old and new text together at most 4 MiB; at most 200,000 tokens (lines or words) per side.

`compare(old-text, new-text, options) -> result<diff-result, toolkit-error>`

Options: `granularity` `line` | `word`; `algorithm` `myers` | `patience` | `histogram`; `ignoreCr` (treat CRLF and LF line ends as equal); `maxRuns` 1..10000.

- Lines include their terminator. Words are maximal runs of whitespace or of non-whitespace, so runs cover the text exactly.
- Result: `{identical, oldTokens, newTokens, stats: {equal, inserted, deleted}, runs, truncated}`. Each run is `{kind: equal|insert|delete, oldStart, oldEnd, newStart, newEnd, oldToken, newToken, tokens}`: byte ranges into each text, first token index on each side, and the number of tokens. A replacement is a delete run followed by an insert run.
- At most `maxRuns` runs are returned (`truncated: true` beyond that); `stats` always cover the whole comparison.
- Myers uses a heuristic with a built-in work limit, so very different inputs return a correct but not necessarily minimal diff instead of taking quadratic time.

`unified(old-text, new-text, options) -> result<string, toolkit-error>`

Options: `algorithm`, `ignoreCr`, `context` 0..100 lines, `oldLabel`, `newLabel` (≤ 1024 bytes, no control characters except tab). Output follows GNU `diff -u` conventions (hunk ranges, `\ No newline at end of file`) and applies with `patch -p0`; empty when the texts are identical. Output at most 16 MiB.

## encoding@0.1.0

Encodings and labels follow the [WHATWG Encoding Standard](https://encoding.spec.whatwg.org/), as browsers do: `latin1`, `iso-8859-1` and `ascii` all mean **windows-1252**. The `replacement` encoding is not offered. Input at most 16 MiB, output at most 32 MiB. An unknown label is `unsupported-format`.

`decode(input: list<u8>, label, options) -> result<decode-result, toolkit-error>`
Options: `policy` `strict` (malformed bytes are `malformed-data`, offset = first bad byte) | `replace` (each malformed sequence becomes U+FFFD and is counted); `bom` `sniff` (a UTF-8/UTF-16 BOM overrides the label and is removed, as browsers do) | `remove` (only a BOM of the label's own encoding is removed) | `keep`. Returns `{text, encoding, bom, bomRemoved, replacements}`; `encoding` is the canonical name actually used.

`encode(text, label, options) -> result<encode-result, toolkit-error>`
Options: `policy` for characters the target cannot represent: `strict` (`invalid-input`, offset = UTF-8 byte offset in the text) | `question-mark` | `html-reference` (`&#NNNN;`, what browsers send in forms); `writeBom` (UTF-8 and UTF-16 only). UTF-16LE/BE output is supported (unlike the WHATWG encoders). Returns `{bytes, encoding, bomWritten, replacements}`.

`transcode(input, from-label, to-label, decode-options, encode-options)` decodes then encodes in one call. `inspect-bom(input)` returns `{bom, bomLength, validUtf8, utf8ErrorOffset, asciiOnly}`; it does **not** guess legacy encodings. `list-encodings()` returns the 39 supported encodings as `{name, canEncode}`.

## regex@0.1.0

Rust [`regex`](https://docs.rs/regex/1/regex/#syntax) syntax. Matching uses finite automata and takes time linear in the input: there is no catastrophic backtracking, and in exchange no look-around and no backreferences. `\w`, `\d`, `\s` and `\b` are Unicode-aware; POSIX classes such as `[[:alpha:]]` are ASCII-only.

Flags record: `caseInsensitive`, `multiLine` (`^`/`$` at line boundaries), `dotMatchesNewLine`. Inline flags such as `(?i)` also work.

Limits: input 4 MiB, pattern 8 KiB, at most 64 groups, nesting depth 100, compiled program 2 MiB (`limit-exceeded` for patterns such as `\w{1000}{1000}`), lazy-DFA cache 4 MiB, returned text and replacement output 16 MiB each, replacement string 64 KiB. Syntax errors are `invalid-input`, with the parser's message (including a caret line).

`find(input, pattern, flags, max-matches: 1..10000) -> result<match-list, toolkit-error>`
Returns `{matches, total, truncated, groups}`. Each match is `{start, end, text, captures}`; captures list only groups that took part, as `{group, name, start, end, text}`. `total` counts every match in the input. Empty matches never split a UTF-8 character.

`replace(input, pattern, flags, replacement, options) -> result<replace-result, toolkit-error>`
Options: `mode` `expand` (`$1`, `${name}`, `$$`; note `$1a` means the group named `1a`, write `${1}a`) | `literal`; `maxReplacements` (0 = all). Returns `{text, replacements}`.

## markdown@0.2.0

CommonMark via [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark), plus the GitHub extensions tables, strikethrough, task lists and footnotes. Input at most 4 MiB.

`analyze(input) -> result<markdown-info, toolkit-error>`
Returns words, `headings` `{level, text, line}`, `links` `{url, title, kind: inline|reference|autolink|email, image, line}`, `codeBlocks` `{language, lines, line}`, `undefinedReferences` `{label, offset, line}` (reference links like `[text][label]` without a definition), `tasksTotal`, `tasksDone`, `tables`, `rawHtml` and `truncated`. Lines are 1-based. Each list holds at most 2,000 entries (`truncated: true`); the counts stay exact.

`to-html(input, options) -> result<render-result, toolkit-error>`
Options: `rawHtml` `escape` (raw HTML is shown as text) | `drop`; `gfm` (the extensions above). Returns `{html, rawHtml, blockedUrls}`; output at most 16 MiB. The HTML is safe by construction:

- raw HTML from the input never reaches the output;
- link and image URLs must be relative, `#fragment`, `http:`, `https:` or (links only) `mailto:`, or for images `data:image/png|gif|jpeg|webp`; others (e.g. `javascript:`, `data:text/html`, SVG) are replaced by `#` (links) or an empty `src` (images) and counted;
- heading attributes (`{#id .class}`) are not enabled, so the input cannot set ids or classes, and table column alignment is not rendered, so the output has no `style` attributes and needs no `'unsafe-inline'`.

Still treat it as untrusted content: show it in a sandboxed frame, as the Markdown microapp does (`<iframe sandbox="" srcdoc=…>`).

`toc(input, options) -> result<table-of-contents, toolkit-error>` (new in 0.2.0)
Options: `minLevel`, `maxLevel` (1–6, `minLevel` ≤ `maxLevel`, else `invalid-input`). Returns `{entries, markdown, truncated}`. Each entry is `{level, text, anchor, line, depth, parent}`, in document order:

- `text` is the heading's plain text (emphasis, links and inline code flattened; images and raw HTML left out); headings inside code blocks are not headings;
- `anchor` follows GitHub's rules (github-slugger): lowercase, keep letters, combining marks, digits, `_`, `-` and spaces, then each space becomes `-`; repeats get `-1`, `-2`, …. Every heading reserves its anchor, also those outside the level range, so anchors match the rendered page on GitHub;
- `depth` is 0 for top-level entries; `parent` is the index in `entries` of the nearest earlier entry with a lower level (skipped levels nest directly, e.g. H4 under H2);
- `markdown` is the tree as a nested list of `[text](#anchor)` links, two spaces of indent per depth, with ASCII punctuation in the text backslash-escaped.

At most 2,000 entries (`truncated: true`). This toolkit's own HTML output has no heading ids, so the anchors are for pages rendered elsewhere (GitHub, GitLab-compatible renderers, static site generators that use the same rule).

## base64@0.1.0

RFC 4648 Base64 with the standard (`+`, `/`) and URL- and filename-safe (`-`, `_`) alphabets, and RFC 2397 `data:` URLs. Input at most 48 MiB (bytes to encode or text to decode), output at most 64 MiB. Error offsets are UTF-8 byte offsets in the input text. Base64 is an encoding, not encryption.

`encode(input: list<u8>, options) -> result<string, toolkit-error>`
Options: `alphabet` `standard` | `url-safe`; `padding` (append `=` to a multiple of 4 characters); `lineLength` 0 (one line) or 4–1024 (`\n` after every N characters: 76 for MIME, 64 for PEM; no trailing newline). Other line lengths are `invalid-input`; a result over 64 MiB is `limit-exceeded`.

`decode(input: string, options) -> result<decode-result, toolkit-error>`
Options: `alphabet` `standard` | `url-safe` | `any` (either, but mixing `+`/`/` with `-`/`_` in one input is an error); `padding` `optional` (absent, or exactly right) | `required` | `forbidden`; `ignoreWhitespace` (skip space, tab, CR, LF, form feed; otherwise they are errors). Returns `{bytes, alphabet, padded, whitespace}` (`alphabet` is `standard` when the input has no `+/-_`). Every defect is `malformed-data` with the offset of the offending character: a character outside the alphabet, data after `=`, a wrong number of `=`, a single leftover character, or non-zero bits after the last whole byte (non-canonical input such as `Zh==`).

`encode-data-url(input: list<u8>, media-type: string) -> result<string, toolkit-error>`
Returns `data:<media-type>;base64,<padded standard Base64>`. The media type is `type/subtype` plus optional `;name=value` parameters, all RFC 2045 tokens (no spaces or quoted strings), at most 255 bytes; otherwise `invalid-input` with the offset in the media type. An empty media type is written as `application/octet-stream`.

`decode-data-url(input: string) -> result<data-url, toolkit-error>`
Returns `{mediaType, base64, bytes}`. Follows the WHATWG fetch rules: the scheme is case-insensitive, surrounding spaces and a `#fragment` are ignored, the payload is percent-decoded, and a header ending in `;base64` (any case) is then Base64-decoded forgivingly (whitespace skipped, either alphabet, padding optional, trailing bits ignored). A missing media type becomes `text/plain;charset=US-ASCII`, and one starting with `;` gets `text/plain` in front. Not starting with `data:` is `invalid-input`; no `,` is `malformed-data`. Base64 error offsets point into the URL unless the payload contained `%` escapes (then no offset).

CLI: `toolkit base64 encode FILE [--url-safe] [--no-padding] [--wrap N]`, `decode FILE [--alphabet any|standard|url-safe] [--padding optional|required|forbidden] [--strict-whitespace]`, `data-url FILE [--media-type TYPE]`, `parse-data-url FILE [--json]`; all take `-o OUT` (default stdout, never overwrites). Decoded bytes are written raw.

## csv@0.1.0

CSV/TSV (RFC 4180 quoting: a quote inside a quoted field is doubled) via the `csv` crate. Input is UTF-8 bytes, at most 16 MiB, 1,000,000 data records and 10,000 fields per record (`limit-exceeded`). Invalid UTF-8 is `malformed-data` at the first bad byte (convert other encodings with the `encoding` module first). A leading UTF-8 BOM is skipped and reported; empty lines are skipped. Nothing is sniffed: the caller chooses the dialect. Error offsets are byte offsets in the input (BOM included); messages name the record and its line.

`read-options` (every operation): `delimiter` and `quote` are one ASCII byte each (1–127, not CR or LF, not equal; otherwise `invalid-input`); `hasHeader` (the first record holds column names); `flexible` (accept records whose field count differs from the first record's; otherwise such a record is `malformed-data`). A quoted field that is never closed would run to the end of the input: `preview`, `toJson` and `convert` reject it (`malformed-data` at its opening quote), `inspect` warns.

`inspect(input, options) -> result<table-info, toolkit-error>`
`{bom, headers, rows, columns, minColumns, raggedRows, formulaCells, columnStats, warnings}`. `rows` excludes the header; `columns`/`minColumns` are the most/fewest fields of any record; `columnStats[i]` is `{name, filled, maxLength, samples}` (non-empty values, longest value in characters, up to 3 distinct values cut to 100 characters). Warnings (at most 20): empty or repeated header names, ragged rows, an unclosed quote, formula-like cells. Always tolerant of ragged rows.

`preview(input, options, start, maxRows) -> result<table-page, toolkit-error>`
`{headers, start, total, rows: [{index, line, fields}]}`: data rows `start .. start+maxRows` (`maxRows` 1–500), `index` 0-based without the header, `line` 1-based start line. A `start` past the end gives no rows.

`to-json(input, options, json) -> result<string, toolkit-error>`
Without a header: `[["a","b"],…]`. With one: `[{"<header>": "<value>",…},…]`, keys in column order. Values are always strings; a (flexible) row shorter than the header gets `null` for the missing columns, a longer row is `malformed-data`. `json.headerNames`: `reject` (an empty or repeated header name is `malformed-data`) or `rename` (empty → `column_<n>`, repeated → `<name>_2`, `<name>_3`, … skipping names already taken). `json.pretty`: two-space indentation, one line per array row or object member. No trailing newline. Output at most 64 MiB.

`convert(input, options, output) -> result<list<u8>, toolkit-error>`
Rewrites every record, the header too. `output`: `delimiter` (1–127, not CR, LF or `"`), `quoteStyle` `necessary` | `always`, `lineEnding` `lf` | `crlf` (after every record), `formulaSafe`, `writeBom`. The output quote is always `"`. `formulaSafe` prefixes `'` to cells starting with `=`, `+`, `-`, `@`, tab or CR unless they are plain decimal numbers (`-5`, `+1.5`), so common spreadsheet apps show them as text; it changes the data and is not a guarantee for every application. Output is deterministic, at most 64 MiB.

CLI: `toolkit csv inspect|preview|to-json|convert FILE` with `-d/--delimiter` (a character or `comma`, `semicolon`, `tab`, `pipe`, `space`), `--quote`, `--no-header`, `--flexible`; `preview [--start N] [--rows N]` and `inspect` print JSON; `to-json [--pretty] [--rename-headers] [-o OUT]`; `convert [--to-delimiter D] [--always-quote] [--crlf] [--formula-safe] [--bom] [-o OUT]`.

## qr@0.1.0

QR code (ISO/IEC 18004 Model 2, versions 1–40) generation via the `qrcode` crate (no renderers; SVG and PNG are written by the module). Text is UTF-8, 1 byte to 4 KiB (empty is `invalid-input`, larger is `limit-exceeded`). It is split into numeric, alphanumeric and byte segments; Kanji mode is never used (the `qrcode` crate's own segmentation would put UTF-8 byte pairs that look like Shift JIS, e.g. "日本", into Kanji mode and readers would show other characters). No ECI header is written: readers detect UTF-8, as with other common generators. Text that does not fit version 40 at the chosen level is `limit-exceeded` (byte-mode capacity: L 2,953, M 2,331, Q 1,663, H 1,273 bytes).

`qr-options`: `ecLevel` `low` | `medium` | `quartile` | `high` (about 7/15/25/30 % restorable); `minVersion` 1–40 (the smallest version that fits and is at least this is used; otherwise `invalid-input`).

`style`: `scale` pixels per module (1–64), `quietZone` light modules per side (0–16; scanners expect 4), `dark` and `light` colors as `0xRRGGBBAA`. `dark` must not be fully transparent and must differ from `light`; a fully transparent `light` means no background (all `invalid-input`).

`encode(text, options) -> result<qr-matrix, toolkit-error>`
`{version, ecLevel, size, modules, segments: [{mode, bytes}], dataBits, capacityBits}`: `size` = 4 × version + 17 (no quiet zone); `modules` is `size × size` bytes row by row, 1 = dark.

`svg(text, options, style) -> result<string, toolkit-error>`
SVG 1.1: `viewBox` in modules (quiet zone included), `width`/`height` = modules × scale, `shape-rendering="crispEdges"`, an optional background `<rect>` and one `<path>` of horizontal runs. Translucent colors use `fill-opacity`. Deterministic, ends with a newline.

`png(text, options, style) -> result<list<u8>, toolkit-error>`
1-bit indexed PNG (palette light, dark; a `tRNS` chunk only for translucent colors), at most 4,096 pixels per edge (`limit-exceeded`). Deterministic.

CLI: `toolkit qr info|svg|png|terminal [FILE | --text TEXT]` with `-e/--ec low|medium|quartile|high` (default medium) and `--min-version N`. A file or stdin (`-`) loses one trailing line break; `--text` is used as given. `info` prints the matrix fields (without `modules`) as JSON. `svg`/`png` take `--scale N` (8), `--quiet-zone N` (4), `--dark COLOR` (`#000000`), `--light COLOR` (`#ffffff`; colors are `#rgb`, `#rrggbb`, `#rrggbbaa` or `transparent`) and `-o OUT` (default stdout, never overwrites). `terminal` prints the code with half-block characters and a 2-module margin, light modules as blocks (dark terminals); `--invert` draws dark modules as blocks.

## pdf@0.4.0

Page count, splitting, merging, and adding and removing password protection (0.2.0 added `merge`, 0.3.0 `encrypt`, 0.4.0 `decrypt`), built on `lopdf` 0.48 (no default features: no threads, no system clock). Input at most 16 MiB; a document with more than 20,000 objects is `limit-exceeded`, and so is a compressed object or cross-reference stream that expands beyond 64 MiB while loading. Input without `%PDF-` in its first 1024 bytes is `unsupported-format`; a file that cannot be parsed, or has no pages, is `malformed-data`. Encrypted PDFs (even ones that open without a password) are `encrypted` for every operation except `decrypt`; decrypt them first. Nothing is rendered and no PDF scripts run.

`page-count(input: list<u8>) -> result<u32, toolkit-error>`

`split(input: list<u8>, ranges: string) -> result<list<part>, toolkit-error>`
One part per comma-separated item: `3` (one page), `2-5`, `8-` (to the last page), `-4` (from page 1), `-` (all pages); whitespace around items is ignored and items may overlap or repeat. An empty `ranges` means one part per page. A page that does not exist, a reversed range, an empty item or anything else is `invalid-input` with `offset` = UTF-8 byte offset of the item; more than 1,000 parts is `limit-exceeded`. Returns `[{firstPage, lastPage, bytes}]` in request order.

`split-every(input: list<u8>, pages-per-part: u32) -> result<list<part>, toolkit-error>`
Consecutive parts of `pages-per-part` pages (the last may be shorter); 0 is `invalid-input`.

Each part is a new PDF with the input's version, catalog and document info, and only the objects its pages reach (content, fonts, images; inherited page-tree attributes such as `MediaBox` and `Resources` keep working). Bookmarks (`/Outlines`) and the tagged-PDF structure tree (`/StructTreeRoot`, `/MarkInfo`) describe the whole document and are not copied. References to pages outside the part (link destinations, form-field widgets) are left dangling, which PDF readers treat as null. All parts together may be at most 64 MiB (`limit-exceeded`). Splitting a signed PDF does not keep a valid signature.

CLI: `toolkit pdf page-count FILE` prints the number. `toolkit pdf split FILE [--pages RANGES | --every N] [-d DIR] [--prefix NAME]` writes `NAME-FIRST.pdf` or `NAME-FIRST-LAST.pdf` into `DIR` (default `.`; `NAME` defaults to the input file name without extension, or `page` for stdin) and prints each path. It checks every destination before writing: an existing file is exit 3, two parts with the same name (a repeated range) is exit 4.

`merge(inputs: list<merge-input>) -> result<list<u8>, toolkit-error>` (0.2.0)
`merge-input` is `{bytes, pages}`; `pages` uses the `split` range syntax and selects pages in the order listed (`"4, 1-3"` reorders; pages may repeat); an empty string takes every page. Returns one new PDF with the selected pages of every input, in input order. 1 to 100 inputs (none is `invalid-input`, more is `limit-exceeded`), each held to the single-document limits above and at most 64 MiB together; the result may have at most 10,000 pages, 100,000 objects and 64 MiB (`limit-exceeded`). Every error caused by one input has its message prefixed with `File N: ` (1-based); a range error's `offset` is the UTF-8 byte offset within that input's `pages`. The catalog `maxBytes` of the module is 64 MiB because of merging; one PDF is still at most 16 MiB.

The merged document has one flat page tree; each page gets its inherited attributes (`Resources`, `MediaBox`, `CropBox`, `Rotate`) copied onto itself. It holds only the objects the selected pages reach, renumbered per input, so identical fonts or images from two inputs are stored twice, while pages of one input share theirs. The PDF version is the highest of the inputs; document info (direct values only) comes from the first input. Catalog-level data is not merged: bookmarks, named destinations, page labels, `/AcroForm` (form fields keep their appearance but are not interactive), the structure tree and document JavaScript. Links to pages that are not included become null; links to included pages point to the first copy of that page. A page listed twice shares its annotations.

CLI: `toolkit pdf merge FILE... [--pages N=RANGES]... -o OUT` (`N` = 1-based input position; each input at most once; `-` reads stdin, at most once; `-o -` writes stdout). An existing `OUT` is exit 3 before anything is read; a bad `--pages` option is exit 4.

`encrypt(input: list<u8>, options: encrypt-options, entropy: list<u8>) -> result<list<u8>, toolkit-error>` (0.3.0)
`encrypt-options` is `{userPassword, ownerPassword, cipher, permissions}`. Returns the whole document (bookmarks, forms and everything else kept) encrypted with the standard security handler. `cipher` `aes256` (default in the apps; revision 6, written as PDF 1.7 with Adobe extension level 8 when the input is older than 2.0) or `aes128` (revision 4; version raised to at least 1.6). RC4 is not offered. Strings and streams, including XMP metadata, are encrypted; the file gets a new random `/ID`; object streams are not used in the output.

`userPassword` opens the document; empty lets anyone open it while the permissions still apply. `ownerPassword` grants every permission; empty means the same as the user password. Both empty is `invalid-input`. AES-256 passwords are UTF-8 (SASLprep-normalized) and at most 127 bytes; AES-128 passwords at most 32 characters, printable Latin-1 only (U+0020–U+007E, U+00A1–U+00FF); anything else is `invalid-input` instead of being silently truncated. Note: macOS Preview/PDFKit only accepts ASCII passwords (pdf.js and Acrobat follow the spec).

`permissions` is `{print, printHighQuality, modify, copy, annotate, fillForms, accessibility, assemble}` (booleans, `true` = allowed for user-password readers). They are written to `/P` and are enforced by readers, not by cryptography.

`entropy`: 32 to 1024 bytes from a cryptographically secure generator (`crypto.getRandomValues` in the browser, the OS generator in the CLI); otherwise `invalid-input`. The component has no host imports, so this is its only randomness: it seeds a SHA-256 counter-mode generator that supplies the file key, salts, AES IVs and `/ID` (getrandom's `custom` backend in the wasm build). The same input, options and entropy give the same bytes. Already encrypted input is `encrypted`; output above 64 MiB is `limit-exceeded`. Encrypting a signed PDF invalidates the signature.

CLI: `toolkit pdf encrypt FILE -o OUT [--user-password PW] [--owner-password PW] [--cipher aes256|aes128] [--deny PERM,...]` (`PERM`: `print`, `print-high-quality`, `modify`, `copy`, `annotate`, `fill-forms`, `accessibility`, `assemble`). Passwords may instead come from `TOOLKIT_PDF_USER_PASSWORD` / `TOOLKIT_PDF_OWNER_PASSWORD` (preferable: options are visible in the process list). No password is exit 4; an existing `OUT` is exit 3 before anything is read; `-` reads stdin, `-o -` writes stdout.

`decrypt(input: list<u8>, password: string) -> result<decrypted, toolkit-error>` (0.4.0)
Returns `{bytes, method, openedWith, permissions}`: the whole document written without encryption, so the permission restrictions go too (as with `qpdf --decrypt`). `password` may be the user or the owner password; `""` opens files whose user password is empty. Standard security handler only: RC4 40-bit (V1), RC4 up to 128-bit (V2, V4 `/V2`), AES-128 (V4 `AESV2`), AES-256 (V5, R5 and R6); passwords are normalized like in readers (PDFDocEncoding up to R4, SASLprep from R5).

`method` is a variant: `{tag: "aes256"}`, `{tag: "aes128"}` or `{tag: "rc4", val: bits}`. `openedWith` is `owner-password` (checked first; a file encrypted without an owner password treats the user password as owner password), `user-password`, or `no-password` (empty password, empty user password). `permissions` (same record as for `encrypt`) is what the file allowed user-password readers; none of it is enforced in `bytes`.

The output keeps the catalog, info dictionary and file identifier; object and cross-reference streams of the input and a linearization dictionary are not carried over (lopdf writes a classic table or one fresh cross-reference stream). The PDF version is kept. Signatures do not survive.

Errors: input that is not encrypted, or a wrong non-empty password, is `invalid-input` ("The password is incorrect"), even for a file that would open without one; `""` for a file that needs a password is `encrypted` ("The PDF needs a password to open"); a security handler lopdf cannot decrypt (e.g. certificates, `/Adobe.PubSec`) is `unsupported-operation`; output above 64 MiB is `limit-exceeded`. Nothing random is drawn: lopdf's revision 3/4 password check pads a computed value with filler bytes, so `decrypt` seeds the component's generator with a constant while it runs.

CLI: `toolkit pdf decrypt FILE -o OUT [--password PW]` (or `TOOLKIT_PDF_PASSWORD`; no password = empty). Prints the method, which password opened the file and the restrictions removed to stderr. Wrong or missing password and unencrypted input are exit 4; an existing `OUT` is exit 3 before anything is read; `-` reads stdin, `-o -` writes stdout.

## CLI exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Negative result: `hash verify` mismatch, `diff` texts differ, `regex find` found nothing |
| 2 | Usage error (bad arguments) |
| 3 | File I/O error (cannot read input or create output; outputs are never overwritten) |
| 4 | Input rejected: over a limit, not UTF-8 where text is required, or refused by the module (message shows its code and byte offset) |
| 5 | Component missing or not the expected version (`pnpm run build <module>`) |
| 6 | Component failure (trap, fuel or memory exhausted) or internal error |

Results go to stdout; diagnostics and warnings (e.g. replacement counts) go to stderr.

## Versioning

text, inspect and image are at 0.2.0 (0.2.0 changed their error type: a breaking change, so they got a new version and deployment folder); markdown is at 0.2.0 (added `toc`); pdf is at 0.4.0 (0.2.0 added `merge`, 0.3.0 `encrypt`, 0.4.0 `decrypt`); the other modules (including base64, csv and qr) are at 0.1.0. Each module's version must agree in four places: `catalog.js`, the WIT `package` line, the crate's Cargo version and `VERSION` in `hosts/cli/src/modules/<module>.rs`. `pnpm run build` refuses to build when they differ (`scripts/versions.mjs`), and `tests/host.test.mjs` checks the same. An exported interface change requires coordinated WIT, host and guest updates, a new semver version and release path. Do not mutate a published immutable release.
