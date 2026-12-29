---
# --- Metadata ---
id: pdf-merge
name: Merge PDFs
summary: Combine PDFs, or chosen pages of them, into one file.
category: pdf
status: stable
version: 0.4.0
module:
  - name: pdf
    version: 0.4.0
    operations: [merge]
hosts:
  web: /pdf-merge/
  cli: toolkit pdf merge
inputs:
  - "1 to 100 unencrypted PDF files (application/pdf), each with an optional page selection"
outputs:
  - "One PDF file (merged.pdf in the browser)"
limits:
  - "16 MiB per input file"
  - "64 MiB for all input files together"
  - "100 input files"
  - "Result at most 10,000 pages, 100,000 objects and 64 MiB"
license: NOASSERTION
updated: 2026-12-29

# --- Keywords (search and discovery) ---
keywords:
  - pdf
  - merge
  - combine
  - join
  - reorder pages

# --- Description ---
description: >-
  Combines several PDFs into one file, in the order you set. For each file you can
  take every page or list pages and ranges, which also lets you reorder or repeat
  pages. Encrypted PDFs must be unlocked first.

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

# Merge PDFs

Combines several PDFs, or chosen pages of them, into one new PDF. Files are merged top to bottom in the list; each file can contribute all of its pages or a selection in any order. The work runs in a Web Worker on your device.

## Quick start

1. Open `/pdf-merge/` and choose or drop two or more PDFs (or click **Use sample**).
2. Put the files in order with **↑** and **↓**; optionally enter pages for a file.
3. Click **Merge**, then **Download merged.pdf**.

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| PDF files | `application/pdf`, `.pdf` | yes | 1 to 100 unencrypted PDFs, each at most 16 MiB, at most 64 MiB together. Choosing or dropping more files adds them to the list. |
| Pages (per file) | Comma-separated pages and ranges | no | Empty (placeholder "all pages") takes every page. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| File order | **↑** Move up, **↓** Move down, **✕** Remove | Order in which files were added | Files are merged top to bottom. |
| Pages | Range list, e.g. `1-3, 5`, `8-`, `4, 1-3` | empty (all pages) | Selects pages in the order listed. Pages may repeat. |

Range syntax: `3` (one page), `2-5`, `8-` (to the last page), `-4` (from page 1), `-` (all pages). Whitespace around items is ignored.

## Output

One PDF, offered as **Download merged.pdf**, plus a summary (number of files, total input size, output size). The result has one flat page tree; its PDF version is the highest of the inputs and its document info comes from the first input.

## Usage

### In the browser

1. Choose or drop PDFs. **Use sample** loads two generated files: `a.pdf` (3 pages, all taken) and `b.pdf` (2 pages, pages `2, 1`).
2. Reorder or remove files; type a page selection next to any file.
3. Click **Merge**. While it runs, the result pane shows "Working locally…" and **Cancel** stops the job.
4. Click **Download merged.pdf**.

### Command line

```sh
toolkit pdf merge FILE... [-p N=RANGES]... -o OUT
```

- `FILE...`: input PDFs in order (at least one); `-` reads stdin, at most once.
- `-p, --pages N=RANGES`: pages to take from input N (1-based position), e.g. `2=1-3,5` or `1=4,1-3`. Repeatable, at most once per input. Inputs without `--pages` contribute every page.
- `-o, --output OUT`: output file; `-` writes stdout. An existing file is never overwritten.

Exit codes: 0 success, 2 usage error, 3 `OUT` already exists (checked before anything is read) or I/O failed, 4 input rejected (more than 100 files, stdin given twice, bad or repeated `--pages`, over a size limit, or refused by the module), 5 component missing, 6 component failure.

### MCP

Not available.

## Examples

### Append two documents

Inputs `a.pdf` (3 pages) and `b.pdf` (2 pages), pages empty. Result: a 5-page `merged.pdf`.

### Pick and reorder pages

Inputs `a.pdf` with pages empty and `b.pdf` with pages `2, 1` (the sample). Result: A pages 1-3, then B page 2, then B page 1.

```sh
toolkit pdf merge a.pdf b.pdf --pages 2=2,1 -o merged.pdf
```

## Limits

- 1 to 100 input files; each at most 16 MiB, all together at most 64 MiB. The browser checks these before reading the files.
- Each input at most 20,000 objects; a compressed stream may expand to at most 64 MiB while loading.
- The result may have at most 10,000 pages, 100,000 objects and 64 MiB (`limit-exceeded`).
- A call that runs longer than 60 seconds is stopped ("Operation timed out; worker terminated").

## Errors

| Error | Cause | What to do |
|---|---|---|
| Add PDFs or use the sample first. | The list is empty. | Add at least one PDF. |
| At most 100 files can be merged at once. | More than 100 files in the list. | Merge in batches. |
| `<name>` exceeds 16.00 MiB | One file is too large. | Split or compress that file first. |
| The files total …; at most 64.00 MiB can be merged at once. | Files too large together. | Merge fewer files at a time. |
| `File N: …` | An error in input N (1-based), e.g. not a PDF, damaged, or encrypted. | Fix or replace that file; unlock encrypted files with [Unlock PDF](../pdf-decrypt/TOOL.md). |
| `File N: Page P does not exist; the document has M pages` | A page selection names a missing page. | Fix the selection; the error points at the byte position within that file's pages. |
| `limit-exceeded`: The merged document would have more than 10000 pages / 100000 objects | Result too big. | Merge fewer pages. |

## Privacy and offline use

The PDFs are read in the browser and processed by the pdf WASM module in a Web Worker on your device. They are not uploaded; the page uses no cookies or analytics and loads nothing from third-party sites. The page and module must be loaded from the server once; after that, merging works without a network until the page is closed. Reloading needs the server, since there is no offline cache.

## Known limitations

- Bookmarks, named destinations, page labels, the structure tree and document JavaScript are not merged.
- Form fields keep their appearance but are no longer interactive (`/AcroForm` is not merged).
- Links to pages that are not included become null; links to a page listed twice point to its first copy. A page listed twice shares its annotations.
- Identical fonts or images from two different inputs are stored twice; pages of one input share theirs.
- Nothing is rendered and no PDF scripts run; there is no page preview.

## See also

- [Split PDF](../pdf-split/TOOL.md)
- [Protect PDF](../pdf-encrypt/TOOL.md)
- [Unlock PDF](../pdf-decrypt/TOOL.md)
- [API reference](../../docs/API.md#pdf040)
