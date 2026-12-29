---
# --- Metadata ---
id: pdf-encrypt
name: Protect PDF
summary: Encrypt a PDF with a password (AES-256) and set what readers may do.
category: pdf
status: stable
version: 0.4.0
module:
  - name: pdf
    version: 0.4.0
    operations: [encrypt]
hosts:
  web: /pdf-encrypt/
  cli: toolkit pdf encrypt
inputs:
  - "One unencrypted PDF file (application/pdf)"
  - "Password to open and/or owner password"
outputs:
  - "One encrypted PDF file (<name>-protected.pdf in the browser)"
limits:
  - "16 MiB input file"
  - "64 MiB output"
  - "AES-256 passwords at most 127 UTF-8 bytes"
  - "AES-128 passwords at most 32 printable Latin-1 characters"
license: NOASSERTION
updated: 2026-12-29

# --- Keywords (search and discovery) ---
keywords:
  - pdf
  - encrypt
  - password
  - protect
  - aes
  - permissions

# --- Description ---
description: >-
  Encrypts a whole PDF with the standard PDF password security (AES-256 or AES-128).
  A password to open, an owner password, or both can be set, and you choose which
  actions readers may perform (print, copy, edit and more). Bookmarks, forms and
  everything else in the document are kept.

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
    No request carries your data or passwords.
  data-stored: none
---

# Protect PDF

Password-protects a PDF with AES so it needs a password to open, and sets what readers may do with it. Use it before sharing a document that should only be opened by people who know the password. The file and the passwords never leave the page; encryption runs in a Web Worker on your device.

## Quick start

1. Open `/pdf-encrypt/` and choose or drop a PDF (or click **Use sample**).
2. Enter the **Password to open** twice; optionally set an **Owner password** and untick permissions under **Readers may**.
3. Click **Encrypt**, then **Download `<name>-protected.pdf`**.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| PDF file | `application/pdf`, `.pdf` | yes | Unencrypted, at most 16 MiB. |
| Password to open | text | one of the two passwords | Needed to open the file. Empty: anyone can open it, the permissions still apply. |
| Repeat password | text | with password to open | Must match the password to open. |
| Owner password | text | one of the two passwords | Grants every permission. Empty: same as the password to open. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Encryption | AES-256 (recommended), AES-128 (older readers) | AES-256 | AES-256 uses security handler revision 6 (PDF 1.7 with Adobe extension level 8 below PDF 2.0); AES-128 uses revision 4 and raises the version to at least 1.6. |
| Print | on/off | on | Allows printing. |
| Print in high quality | on/off | on | Allows high-quality printing. |
| Copy text and images | on/off | on | Allows copying content. |
| Edit | on/off | on | Allows modifying the document. |
| Comment | on/off | on | Allows adding annotations. |
| Fill in forms | on/off | on | Allows filling form fields. |
| Insert, rotate or delete pages | on/off | on | Allows assembling the document. |
| Screen readers | on/off | on | Allows text extraction for accessibility. |

Permissions apply to readers who open the file with the password to open; the owner password lifts them.

## Output

One encrypted PDF, offered as **Download `<name>-protected.pdf`** (`<name>` is the input file name without `.pdf`, or `document`), plus a summary: file, encryption, how it opens, how many permissions were withheld, and output size. Strings and streams, including XMP metadata, are encrypted and the file gets a new random `/ID`.

## Usage

### In the browser

1. Choose or drop a PDF, or click **Use sample** (a one-page PDF that reads "Confidential").
2. Enter and repeat the password to open, or leave both empty and set only an owner password.
3. Choose the encryption and untick any permissions to withhold.
4. Click **Encrypt**. While it runs, **Cancel** stops the job.
5. Click the download link. Random bytes for keys, salts and IVs come from `crypto.getRandomValues`.

### Command line

```sh
toolkit pdf encrypt FILE -o OUT [--user-password PW] [--owner-password PW] [--cipher aes256|aes128] [--deny PERM,...]
```

- `FILE`: input PDF; `-` reads stdin. `-o, --output OUT`: output file; `-` writes stdout; never overwritten.
- `--user-password PW` (or `TOOLKIT_PDF_USER_PASSWORD`): password to open.
- `--owner-password PW` (or `TOOLKIT_PDF_OWNER_PASSWORD`): password that grants every permission.
- `--cipher`: `aes256` (default) or `aes128`.
- `--deny`: comma-separated permissions to withhold: `print`, `print-high-quality`, `modify`, `copy`, `annotate`, `fill-forms`, `accessibility`, `assemble`.

Prefer the environment variables: options are visible to other local users in the process list and shell history. Exit codes: 0 success, 2 usage error, 3 `OUT` already exists (checked before anything is read) or I/O failed, 4 no password given or input rejected by the module, 5 component missing, 6 component failure or no operating-system randomness.

### MCP

Not available.

## Examples

### Password to open, no printing

Input `contract.pdf`, password to open `s3cret` (repeated), AES-256, **Print** and **Print in high quality** unticked. Result: `contract-protected.pdf`; the summary shows "Opens with: password" and "Restrictions: 2 permissions withheld".

```sh
TOOLKIT_PDF_USER_PASSWORD=s3cret toolkit pdf encrypt contract.pdf -o contract-protected.pdf --deny print,print-high-quality
```

### Restrictions only

Leave the password to open empty and set an owner password. Anyone can open the file, but readers apply the withheld permissions ("Opens with: no password (permissions protected)").

## Limits

- Input at most 16 MiB and 20,000 objects; output at most 64 MiB (`limit-exceeded`).
- AES-256 passwords: UTF-8 (SASLprep-normalized), at most 127 bytes.
- AES-128 passwords: at most 32 characters, printable Latin-1 only (U+0020–U+007E, U+00A1–U+00FF). Longer or other passwords are refused instead of being silently truncated.
- A call that runs longer than 60 seconds is stopped ("Operation timed out; worker terminated").

## Errors

| Error | Cause | What to do |
|---|---|---|
| The two passwords to open do not match. | Typo in "Repeat password". | Enter the same password twice. |
| Set a password to open, an owner password, or both. | Both passwords empty. | Set at least one password. |
| `invalid-input`: The user/owner password is longer than 127 bytes (UTF-8) | AES-256 password too long. | Use a shorter password. |
| `invalid-input`: The … password contains …; AES-128 passwords may only use printable Latin-1 characters (use AES-256) | Character outside Latin-1 with AES-128. | Choose AES-256 or change the password. |
| `invalid-input`: The … password is longer than 32 characters; AES-128 would ignore the rest (use AES-256) | AES-128 password too long. | Choose AES-256 or shorten the password. |
| `encrypted`: The PDF is encrypted; decrypt it first | The input is already protected. | Remove the protection with [Unlock PDF](../pdf-decrypt/TOOL.md) first. |
| `unsupported-format` / `malformed-data` | Not a PDF, or a damaged one. | Choose a valid PDF. |
| `limit-exceeded`: The encrypted PDF would be larger than 67108864 bytes | Output too large. | Use a smaller file. |

## Privacy and offline use

The PDF and the passwords stay in the page: encryption runs in the pdf WASM module in a Web Worker on your device, and nothing is uploaded. The page uses no cookies or analytics and loads nothing from third-party sites. The page and module must be loaded from the server once; after that, encryption works without a network until the page is closed. Reloading needs the server, since there is no offline cache.

## Known limitations

- Permissions are enforced by PDF readers, not by cryptography; the password to open is the real barrier.
- A forgotten password cannot be recovered.
- Digital signatures do not survive encryption.
- RC4 and certificate (public-key) encryption are not offered.
- macOS Preview/PDFKit only accepts ASCII passwords; a file protected with a non-ASCII password opens in pdf.js and Acrobat but not in PDFKit-based viewers.
- The output does not use object streams.

## See also

- [Unlock PDF](../pdf-decrypt/TOOL.md)
- [Split PDF](../pdf-split/TOOL.md)
- [Merge PDFs](../pdf-merge/TOOL.md)
- [API reference](../../docs/API.md#pdf040)
