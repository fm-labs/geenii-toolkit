---
# --- Metadata ---
id: pdf-decrypt
name: Unlock PDF
summary: Remove a PDF's password and its print or copy restrictions.
category: pdf
status: stable
version: 0.4.0
module:
  - name: pdf
    version: 0.4.0
    operations: [decrypt, encrypt]
hosts:
  web: /pdf-decrypt/
  cli: toolkit pdf decrypt
inputs:
  - "One password-protected PDF file (application/pdf)"
  - "Password to open or owner password (empty if the file opens without one)"
outputs:
  - "One unencrypted PDF file (<name>-unlocked.pdf in the browser)"
limits:
  - "16 MiB input file"
  - "64 MiB output"
  - "Standard password security only (RC4 40/128-bit, AES-128, AES-256)"
license: NOASSERTION
updated: 2026-12-29

# --- Keywords (search and discovery) ---
keywords:
  - pdf
  - decrypt
  - unlock
  - remove password
  - permissions
  - restrictions

# --- Description ---
description: >-
  Opens a password-protected PDF with its password to open or its owner password
  and saves a copy without encryption or permission restrictions. Files that open
  without a password but restrict printing or copying can be unlocked with an empty
  password. Shows how the file was protected and which restrictions were removed.

# --- Offline usage ---
offline:
  supported: false
  notes: >-
    The page and its WASM module are fetched from the server on first use. Once the
    module is loaded it keeps working without a network until the page is closed,
    but reloading the page needs the server. There is no service worker or offline cache.

# --- On-device only ---
on-device-only: true
privacy:
  network-requests: >-
    Only the page's own static files and the pdf WASM module, from the same server.
    No request carries your data or password.
  data-stored: none
---

# Unlock PDF

Removes the password and the permission restrictions from a PDF you can open. Enter the password to open or the owner password, and the tool saves an unencrypted copy. Only unlock files you are entitled to. The file and the password never leave the page; decryption runs in a Web Worker on your device.

## Quick start

1. Open `/pdf-decrypt/` and choose or drop a protected PDF (or click **Use sample**).
2. Enter its password, or leave the field empty if the file opens without one.
3. Click **Remove password**, then **Download `<name>-unlocked.pdf`**.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| Protected PDF | `application/pdf`, `.pdf` | yes | Encrypted with the standard password security, at most 16 MiB. |
| Password | text | no | Password to open or owner password. Empty only for files that open without a password. |

## Options

None besides the password. The encryption method is detected from the file.

## Output

One unencrypted PDF, offered as **Download `<name>-unlocked.pdf`** (`<name>` is the input file name without `.pdf` and without a trailing `-protected`, or `document`). The summary shows:

- **Was encrypted with**: AES-256, AES-128 or RC4 with its key length (e.g. "RC4 128-bit").
- **Opened with**: no password needed, password to open, or owner password (the owner password is checked first).
- **Restrictions removed**: the permissions the file withheld (print, print in high quality, copy, edit, comment, fill in forms, insert/rotate/delete pages, screen readers), or "none".
- **Output**: the file size.

The output keeps the catalog, document info and file identifier and the PDF version. Object streams, cross-reference streams and linearization of the input are not carried over.

## Usage

### In the browser

1. Choose or drop a protected PDF. **Use sample** encrypts a built-in one-page PDF on the spot with AES-256, password `sample` and copying withheld, and fills in the password.
2. Enter the password.
3. Click **Remove password**. While it runs, **Cancel** stops the job.
4. Click the download link.

### Command line

```sh
toolkit pdf decrypt FILE -o OUT [--password PW]
```

- `FILE`: encrypted PDF; `-` reads stdin. `-o, --output OUT`: output file; `-` writes stdout; never overwritten.
- `--password PW` (or `TOOLKIT_PDF_PASSWORD`): user or owner password. Without it the empty password is used. Prefer the environment variable: options are visible to other local users.

Prints the method, which password opened the file and the restrictions removed to stderr, e.g. `Decrypted: AES-256, opened with the user password; restrictions removed: copy`. Exit codes: 0 success, 2 usage error, 3 `OUT` already exists (checked before anything is read) or I/O failed, 4 wrong or missing password, unencrypted input or other rejected input, 5 component missing, 6 component failure.

### MCP

Not available.

## Examples

### Unlock the sample

Click **Use sample**, then **Remove password**. Result: `sample-unlocked.pdf`; summary "Was encrypted with: AES-256", "Opened with: owner password" (the sample has no separate owner password, so its password counts as owner password), "Restrictions removed: copy".

### Lift restrictions from a file that opens without a password

Input a PDF that opens freely but forbids printing; leave the password empty. Result: "Opened with: no password needed", "Restrictions removed: print, …".

```sh
toolkit pdf decrypt restricted.pdf -o restricted-unlocked.pdf
```

## Limits

- Input at most 16 MiB and 20,000 objects; output at most 64 MiB (`limit-exceeded`).
- Supported: standard security handler with RC4 40-bit, RC4 up to 128-bit, AES-128 and AES-256. Certificate-protected files are not supported.
- A call that runs longer than 60 seconds is stopped ("Operation timed out; worker terminated").

## Errors

| Error | Cause | What to do |
|---|---|---|
| `invalid-input`: The password is incorrect | Wrong non-empty password (also when the file would open without one). | Check the password, or leave it empty for files that open freely. |
| `encrypted`: The PDF needs a password to open | Empty password for a file that needs one. | Enter the password to open or the owner password. |
| `invalid-input`: The PDF is not encrypted | The input has no encryption. | Nothing to do; the file is already unlocked. |
| `unsupported-operation`: Cannot decrypt this PDF: … | Another security handler, e.g. certificates. | Not supported by this tool. |
| `unsupported-format` / `malformed-data` | Not a PDF, or a damaged one. | Choose a valid PDF. |
| `limit-exceeded`: The decrypted PDF would be larger than 67108864 bytes | Output too large. | Not supported for this file. |

## Privacy and offline use

The PDF and the password stay in the page: decryption runs in the pdf WASM module in a Web Worker on your device, and nothing is uploaded. The page uses no cookies or analytics and loads nothing from third-party sites. The page and module must be loaded from the server once; after that, unlocking works without a network until the page is closed. Reloading needs the server, since there is no offline cache.

## Known limitations

- Certificate (public-key) protected files cannot be unlocked.
- Digital signatures do not survive decryption.
- You need a password: the tool does not recover or guess forgotten passwords.

## See also

- [Protect PDF](../pdf-encrypt/TOOL.md)
- [Split PDF](../pdf-split/TOOL.md)
- [Merge PDFs](../pdf-merge/TOOL.md)
- [API reference](../../docs/API.md#pdf040)
