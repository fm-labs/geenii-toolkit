---
# --- Metadata ---
id: pdf-split
name: Split PDF
summary: One file per page, per page range, or per group of pages.
category: pdf
status: stable
version: 0.4.0
module:
  - name: pdf
    version: 0.4.0
    operations: [split, splitEvery]
hosts:
  web: /pdf-split/
  cli: toolkit pdf split
inputs:
  - "One unencrypted PDF file (application/pdf)"
outputs:
  - "One PDF file per page, per range, or per group of N pages"
limits:
  - "16 MiB input file"
  - "20,000 objects per document"
  - "1,000 output files"
  - "64 MiB output in total"
license: NOASSERTION
updated: 2026-12-29

# --- Keywords (search and discovery) ---
keywords:
  - pdf
  - split
  - extract pages
  - page range
  - separate pages

# --- Description ---
description: >-
  Splits one PDF into several PDF files: one file per page, one file per page
  range (for example "1-3, 5, 8-"), or consecutive groups of N pages. Each part
  keeps only the content its pages use. Encrypted PDFs must be unlocked first.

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
    No request carries your data.
  data-stored: none
---

# Split PDF

Splits a PDF into several files: one per page, one per page range you list, or one per group of N consecutive pages. Use it to pull chapters or single pages out of a larger document. The work runs in a Web Worker on your device.

## Quick start

1. Open `/pdf-split/` and choose or drop a PDF (or click **Use sample** for a three-page test file).
2. Under **Split into**, pick **One file per page**, **One file per range** or **Groups of N pages**.
3. Click **Split**, then click each file name in the result list to download it.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| PDF file | `application/pdf`, `.pdf` | yes | Unencrypted, at most 16 MiB. The file must contain `%PDF-` in its first 1024 bytes. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Split into | One file per page, One file per range, Groups of N pages | One file per page | Chooses how the document is cut. |
| Pages or ranges | Comma-separated pages and ranges | `1-2, 3` | Shown for "One file per range". Each item becomes one file. |
| Pages per file | Whole number, at least 1 | `2` | Shown for "Groups of N pages". The last file may have fewer pages. |

Range syntax: `3` (one page), `2-5`, `8-` (to the last page), `-4` (from page 1), `-` (all pages). Whitespace around items is ignored; items may overlap or repeat. Files are returned in the order you list them.

## Output

A summary (file name, input size, number of output files and their total size) and a list of download links, one per part. Each file is named `<name>-<first>.pdf` for a single page or `<name>-<first>-<last>.pdf` for a range, where `<name>` is the input file name without `.pdf` (or `document`). Each part is a new PDF with the input's version, catalog and document info.

## Usage

### In the browser

1. Choose or drop a PDF onto the drop area, or click **Use sample** (a three-page PDF whose pages read "Page 1" to "Page 3").
2. Select a split mode and, if needed, enter ranges or the pages per file.
3. Click **Split**. While it runs, the result pane shows "Working locally…" and a **Cancel** button stops the job.
4. Click a file name to download it. Download links are released when you split again or leave the page.

### Command line

```sh
toolkit pdf split FILE [--pages RANGES | --every N] [-d DIR] [--prefix NAME]
```

- `-p, --pages RANGES`: one output file per range, same syntax as above. Without `--pages` or `--every`: one file per page.
- `--every N`: N consecutive pages per file. Cannot be combined with `--pages`.
- `-d, --output-dir DIR`: directory for the output files (must exist; default `.`).
- `--prefix NAME`: file name prefix (default: input file name without extension, or `page` when reading stdin with `-`).

Writes `NAME-FIRST.pdf` or `NAME-FIRST-LAST.pdf` and prints each path. Every destination is checked before anything is written. Exit codes: 0 success, 2 usage error, 3 an output file already exists or I/O failed (files are never overwritten), 4 input rejected (including two parts with the same name from a repeated range, or a bad `--prefix`), 5 component missing, 6 component failure. `toolkit pdf page-count FILE` prints the number of pages.

### MCP

Not available.

## Examples

### Every page as its own file

Input `report.pdf` (3 pages), mode "One file per page". Result: `report-1.pdf`, `report-2.pdf`, `report-3.pdf`.

### Ranges

Input `report.pdf` (10 pages), mode "One file per range", ranges `1-3, 5, 8-`. Result: `report-1-3.pdf`, `report-5.pdf`, `report-8-10.pdf`.

```sh
toolkit pdf split report.pdf --pages "1-3,5,8-" -d out
```

### Groups of pages

Input with 5 pages, "Groups of N pages" with 2. Result: pages 1-2, 3-4 and 5.

## Limits

- Input at most 16 MiB; larger files are refused before processing ("File exceeds 16.00 MiB").
- At most 20,000 objects per document; a compressed object or cross-reference stream may expand to at most 64 MiB while loading (`limit-exceeded`).
- At most 1,000 output files; all parts together at most 64 MiB (`limit-exceeded`).
- A call that runs longer than 60 seconds is stopped ("Operation timed out; worker terminated").

## Errors

| Error | Cause | What to do |
|---|---|---|
| `unsupported-format`: Not a PDF file (no %PDF- header in the first 1024 bytes) | The file is not a PDF. | Choose a PDF file. |
| `malformed-data`: Cannot read the PDF / The PDF has no pages | The file is damaged or empty. | Repair or re-export the PDF. |
| `encrypted`: The PDF is encrypted; decrypt it first | The PDF is password-protected (even if it opens without a password). | Remove the protection with [Unlock PDF](../pdf-decrypt/TOOL.md) first. |
| `invalid-input`: Page N does not exist; the document has M pages | A range names a page past the end. | Fix the range. The error shows the byte position of the item. |
| `invalid-input`: Range "…" ends before it starts | A reversed range such as `5-2`. | Write the range in ascending order. |
| `invalid-input`: "…" is not a page or page range / Empty item in the page-range list | Bad syntax, e.g. letters or `1,,3`. | Use the range syntax above. |
| Pages per file must be a whole number of at least 1. | Bad value in "Pages per file". | Enter 1 or more. |
| `limit-exceeded` | Too many parts, too much output, or too many objects. | Split into fewer or larger parts, or split a smaller file. |

## Privacy and offline use

The PDF is read in the browser and processed by the pdf WASM module in a Web Worker on your device. It is not uploaded; the page uses no cookies or analytics and loads nothing from third-party sites. The page and module must be loaded from the server once; after that, splitting works without a network until the page is closed. Reloading needs the server, since there is no offline cache.

## Known limitations

- Bookmarks and the tagged-PDF structure tree are not copied.
- Links and form fields that point to pages outside a part stop working (readers treat them as null).
- Splitting a signed PDF does not keep a valid signature.
- In the browser, a repeated range produces two downloads with the same file name; the CLI refuses this.
- Nothing is rendered and no PDF scripts run; there is no page preview.

## See also

- [Merge PDFs](../pdf-merge/TOOL.md)
- [Protect PDF](../pdf-encrypt/TOOL.md)
- [Unlock PDF](../pdf-decrypt/TOOL.md)
- [API reference](../../docs/API.md#pdf040)
