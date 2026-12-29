---
id: hash-checksum
name: File checksum
summary: SHA-256, SHA-512 and BLAKE3; verify a download.
category: file
status: stable
version: 0.1.0
module:
  - name: hash
    version: 0.1.0
    operations: [digestMany, verify]
hosts:
  web: /hash-checksum/
  cli: toolkit hash digest
  mcp: [file_hash]
inputs:
  - "Any file (bytes)"
  - "Optional expected checksum (hex digest)"
outputs:
  - "Lowercase hex digests (SHA-256, SHA-512, BLAKE3)"
  - "Match / no match verdict against the expected checksum"
  - "JSON summary (copy)"
limits:
  - "64 MiB input file"
  - "1 to 3 distinct algorithms per call"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - checksum
  - hash
  - sha256
  - sha512
  - blake3
  - digest
  - verify
  - integrity

description: >-
  Calculates SHA-256, SHA-512 and BLAKE3 digests of a file in one pass and can
  compare the file with a published checksum. Use it to check that a download
  arrived intact. Choose which digests to show and, optionally, paste an expected
  hex digest and its type to verify.

offline:
  supported: false
  notes: >-
    The page and its WASM module are fetched from the server on first use. Once the
    module is loaded it keeps working without a network until the page is closed, but
    reloading needs the server. There is no service worker or offline cache.

on-device-only: true
privacy:
  network-requests: none
  data-stored: none
---

# File checksum

Calculates the SHA-256, SHA-512 and/or BLAKE3 digest of a file and optionally checks it against an expected value, such as the checksum published next to a download. A match shows the file is intact; it does not show who made it.

## Quick start

1. Open `/hash-checksum/` and choose or drop a file.
2. Tick the digests you want (SHA-256 and BLAKE3 are ticked by default).
3. Optionally paste the published checksum and pick its type.
4. Click **Calculate**.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| File | any file type | yes | At most 64 MiB. **Use sample** loads `abc.txt` containing `abc`. |
| Expected checksum | hex digest | no | Only the first word is used, so a line such as `<hex>  file.iso` works. Either case; no `0x` prefix. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Digests | SHA-256, SHA-512, BLAKE3 | SHA-256 and BLAKE3 | Digests to calculate and show. |
| Checksum type | SHA-256, SHA-512, BLAKE3 | SHA-256 | Algorithm used to verify the expected checksum. |

At least one digest must be ticked, or an expected checksum pasted.

## Output

- When an expected checksum was given: a verdict, `✓ Match: the file's SHA-256 checksum equals the expected value.` or `✗ No match: …differs from the expected value.`
- The file name and size.
- One row per digest (lowercase hex) with its own **Copy** button. If the verify algorithm was not ticked, its digest is shown too.

**Copy JSON** copies `{file, bytes, digests[{algorithm, hex}], verification}` (`verification` only when verifying: `{algorithm, matches, expectedHex, actualHex}`). There is no download button.

## Usage

### In the browser

1. Choose or drop a file, or click **Use sample**.
2. Tick the digests under **Digests**.
3. To verify, paste the checksum into **Expected checksum (optional)** and set **Checksum type**.
4. Click **Calculate**. While it runs, **Cancel** stops the job.
5. Copy a single digest with its **Copy** button, or everything with **Copy JSON**.

### Command line

```sh
toolkit hash digest [-a sha256|sha512|blake3]... [--format json|text] <input>
toolkit hash verify -a sha256|sha512|blake3 --expected HEX <input>
```

- `digest`: `<input>` may be `-` for stdin. Repeat `-a`/`--algorithm` for several digests in one pass (default `sha256`). `--format json` (default) prints `{"bytes": n, "digests": [{"algorithm", "hex"}]}`; `--format text` prints `<hex>  <path>` lines (sha256sum-style).
- `verify`: prints `{algorithm, matches, expectedHex, actualHex}` as JSON. `--expected` takes hex digits only (either case), exact length.
- Exit codes: 0 success or match, 1 verify mismatch, 2 usage error, 3 file I/O error, 4 input rejected (over 64 MiB, or invalid expected digest), 5 component missing or wrong version, 6 component failure.

### MCP

Tool `file_hash` (read-only), only offered when the server is started with `--root`. Arguments: `path` (relative to the first root, or absolute inside one) and `algorithms` (1–3 of `sha256`, `sha512`, `blake3`; default `["sha256"]`). Files up to 64 MiB. Result (`structuredContent`): `{path, bytes, digests[{algorithm, hex}]}`; the text content has `<algorithm>  <hex>  <path>` lines. There is no MCP verify tool.

```json
{ "name": "file_hash", "arguments": { "path": "dist/app.tar.gz", "algorithms": ["sha256", "blake3"] } }
```

## Examples

### Digest the sample

File `abc.txt` (`abc`, 3 bytes), SHA-256 and BLAKE3:

```sh
toolkit hash digest -a sha256 -a blake3 --format text abc.txt
```

```text
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  abc.txt
6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85  abc.txt
```

### Verify a download

```sh
toolkit hash verify -a sha256 --expected ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad abc.txt
```

Prints `"matches": true` and exits 0; a different file exits 1.

## Limits

- Files at most 64 MiB. In the page, a larger file fails with `File exceeds 64.00 MiB`; in the module, with `limit-exceeded`.
- 1 to 3 distinct algorithms per call; an empty or repeated list is `invalid-input`.

## Errors

| Error | Cause | What to do |
|---|---|---|
| Choose at least one digest or paste a checksum to verify. | Nothing ticked and no expected checksum | Tick a digest or paste a checksum. |
| Choose a file or use the sample first. | No file chosen | Choose a file. |
| `invalid-input`: Expected digest may contain only hexadecimal digits; found … | Non-hex character (shown with its byte offset) | Paste only the hex digest. |
| `invalid-input`: A sha256 digest has 64 hex digits; got N | Wrong length for the checksum type | Check the checksum type (SHA-512 has 128 digits, SHA-256 and BLAKE3 64). |
| `limit-exceeded`: Input is N bytes; maximum is 67108864 bytes | File over 64 MiB | Use a tool without this limit. |

A mismatch is a result, not an error.

## Privacy and offline use

The file is read and hashed in a Web Worker on your device; it is never uploaded. The server only delivers the page and the WASM module; the tool sends no requests with your data, sets no cookies, uses no analytics and loads nothing from third-party sites. Nothing is stored.

There is no offline cache: the page and module must be fetched from the server. After the module has loaded, it keeps working without a network until the page is closed. The CLI and the MCP server (a proof of concept; file tools only with `--root`) also run locally.

## Known limitations

- A matching checksum only proves authenticity if the expected value comes from a trusted source. No signatures, no password hashing.
- Only SHA-256, SHA-512 and BLAKE3 (32-byte output); no MD5 or SHA-1.
- Only the first word of the pasted checksum is used; the rest of the line is ignored.

## See also

- [File ⇄ Base64](../file-base64/TOOL.md)
- [API reference: hash](../../docs/API.md#hash010)
- [MCP server](../../docs/MCP.md)
- [CLI exit codes](../../docs/API.md#cli-exit-codes)
