---
id: csv-convert
name: CSV viewer & converter
summary: Page through a CSV table; save it as JSON, CSV or TSV.
category: data
status: stable
version: 0.1.0
module:
  - name: csv
    version: 0.1.0
    operations: [inspect, preview, toJson, convert]
hosts:
  web: /csv-convert/
  cli: "toolkit csv inspect|preview|to-json|convert"
inputs:
  - "CSV or TSV file, UTF-8 text (.csv, .tsv, .txt; text/csv, text/tab-separated-values, text/plain)"
outputs:
  - "Table summary, warnings and a paginated preview"
  - "JSON file (application/json)"
  - "CSV file with comma or semicolon delimiter (text/csv)"
  - "TSV file (text/tab-separated-values)"
limits:
  - "16 MiB input file"
  - "1,000,000 data records"
  - "10,000 fields per record"
  - "64 MiB output"
license: NOASSERTION
updated: 2026-12-29

keywords:
  - csv
  - tsv
  - json
  - table
  - delimiter
  - spreadsheet
  - convert

description: >-
  Reads a UTF-8 CSV or TSV file, shows its row and column counts, warnings
  (empty or repeated column names, ragged rows, an unclosed quote, formula-like
  cells) and a paginated table. It can save the table as JSON, as CSV with a comma
  or semicolon, or as TSV, with options for quoting, line endings, a byte order
  mark and spreadsheet-safe export.

offline:
  supported: false
  notes: >-
    The page and its WASM module are fetched from the server on first use. Once the
    module is loaded it keeps working without a network until the page is closed,
    but reloading the page needs the server. There is no service worker or offline cache.

on-device-only: true
privacy:
  network-requests: none
  data-stored: none
---

# CSV viewer & converter

CSV viewer & converter looks inside a CSV or TSV file and converts it. It reports the number of rows and columns and possible problems, lets you page through the table, and saves the data as JSON, CSV (comma or semicolon) or TSV. Use it to check an export before importing it elsewhere, to change the delimiter, or to get JSON from a spreadsheet export. Quoting follows RFC 4180 (a quote inside a quoted field is doubled).

## Quick start

1. Open `/csv-convert/` and choose or drop a CSV or TSV file (or click **Use sample**).
2. Select the **Delimiter** of the file and what to **Convert to**.
3. Click **Open**, then the download link (for example **Download people.json**).

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| CSV/TSV file | UTF-8 text | yes | Up to 16 MiB, 1,000,000 data records, 10,000 fields per record. A leading UTF-8 BOM is skipped; empty lines are skipped. |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| Delimiter | Comma `,`, Semicolon `;`, Tab, Pipe `\|` | Comma | Field delimiter of the input. The quote character is always `"`. |
| Convert to | JSON, CSV (comma), CSV (semicolon), TSV (tab), Nothing (preview only) | JSON | Output format. "Nothing" only shows the summary and table. |
| First row holds column names | on/off | on | The first record is the header. |
| Allow rows with a different number of fields | on/off | off | Accept records whose field count differs from the first record. |
| Indent (JSON) | on/off | on | Two-space indentation, one line per array row or object member. |
| Rename empty and repeated column names (JSON) | on/off | off | Empty names become `column_<n>`, repeated names `<name>_2`, `<name>_3`, …; when off, such names are an error. |
| Spreadsheet-safe (CSV/TSV) | on/off | off | Prefixes `'` to cells starting with `=`, `+`, `-`, `@`, tab or CR unless they are plain numbers. |
| Quote every field (CSV/TSV) | on/off | off | Quote all fields instead of only where necessary. |
| Windows line endings (CRLF) (CSV/TSV) | on/off | off | End every record with CRLF instead of LF. |
| Add a UTF-8 byte order mark (CSV/TSV) | on/off | off | Start the output with a BOM (helps some spreadsheet apps such as Excel). |

The JSON options are shown only for JSON output, the CSV/TSV options only for CSV or TSV output.

## Output

- A summary: file name, rows (plus "+ header"), columns (a range such as `3–5` when rows differ), and whether a byte order mark was found.
- Warnings, if any (at most 20).
- A table preview with 50 rows per page (**← Previous** / **Next →**). Cells longer than 200 characters are cut with `…`; missing fields of short rows and extra fields of long rows are marked.
- The converted file with its size and a download link:
  - JSON: `<name>.json`. Without a header an array of arrays; with a header an array of objects keyed by column name. Values are always strings; a (flexible) row shorter than the header gets `null`.
  - CSV: `<name>-converted.csv` when the input ends in `.csv`, otherwise `<name>.csv`.
  - TSV: `<name>.tsv`.
- **Copy** copies the JSON text (JSON output only, up to 4 Mi characters).

## Usage

### In the browser

1. Choose a file or drop it on the drop area. **Use sample** loads a small `people.csv` with quoted commas, doubled quotes, a line break in a field and a formula-like cell, and sets the delimiter to comma.
2. Set the delimiter, the header and ragged-row options, and the output format with its options.
3. Click **Open**. The module is loaded on the first run; its state is shown in the panel header.
4. Click **Cancel** while a job runs to stop it; this terminates the worker.
5. Page through the table, then download or copy the result.

### Command line

```sh
toolkit csv inspect FILE [read options]
toolkit csv preview FILE [read options] [--start N] [--rows N]
toolkit csv to-json FILE [read options] [--pretty] [--rename-headers] [-o OUT]
toolkit csv convert FILE [read options] [--to-delimiter D] [--always-quote] [--crlf] [--formula-safe] [--bom] [-o OUT]
```

- Read options: `-d, --delimiter` (one ASCII character or `comma`, `semicolon`, `tab`, `pipe`, `space`; default `,`), `--quote` (default `"`), `--no-header`, `--flexible`.
- `inspect` prints headers, row and column counts, per-column statistics and warnings as JSON.
- `preview` prints data rows from `--start` (default 0), at most `--rows` (default 20, 1–500), as JSON.
- `to-json` and `convert` write to `-o, --output` (default `-`, stdout). An existing file is never overwritten.
- `convert --to-delimiter` takes the same names as `--delimiter` (default `,`).
- `FILE` can be `-` for stdin.

Exit codes: 0 success, 2 usage error, 3 file I/O error, 4 input rejected (over a limit, not UTF-8, or refused by the module; the message shows its code and byte offset), 5 component missing or wrong version, 6 component failure.

### MCP

Not available.

## Examples

### Semicolon CSV to TSV

```sh
toolkit csv convert export.csv --delimiter semicolon --to-delimiter tab -o export.tsv
```

### CSV to pretty JSON

Input `people.csv` with header `id,name,city,note`, **Convert to** JSON, **Indent** on. Result `people.json`: an array of objects such as `{"id": "1", "name": "Ada Lovelace", …}`.

```sh
toolkit csv to-json people.csv --pretty -o people.json
```

## Limits

- Input at most 16 MiB of UTF-8, 1,000,000 data records and 10,000 fields per record (`limit-exceeded`). The page refuses a larger file before loading the module ("File exceeds 16.00 MiB").
- JSON and CSV/TSV output at most 64 MiB (`limit-exceeded`).
- The page shows 50 rows per page; the CLI `preview` returns at most 500 rows per call.
- In the browser an operation that runs longer than 60 seconds is stopped and the worker terminated.

## Errors

| Error | Cause | What to do |
|---|---|---|
| `malformed-data` ("The input is not valid UTF-8; …") | The file is in another encoding. | Convert it to UTF-8 with [Convert encoding](../encoding-convert/) first. |
| `malformed-data` ("Record N (line L) has X fields but the first record has Y; …") | Ragged row without the flexible option. | Turn on **Allow rows with a different number of fields** (`--flexible`). |
| `malformed-data` ("A quoted field is never closed; …") | A quote is opened but never closed. | Fix the quote in the file or pick the right delimiter. |
| `malformed-data` ("Column N has an empty name; …" / "Column N repeats the name …") | JSON export with empty or repeated header names. | Turn on **Rename empty and repeated column names** (`--rename-headers`). |
| `malformed-data` ("Record N (line L) has X fields but the header has Y") | JSON export of a row longer than the header. | Fix the row or turn off the header option. |
| `limit-exceeded` | Over 16 MiB, 1,000,000 records, 10,000 fields per record or 64 MiB output. | Split the file. |
| `invalid-input` | Delimiter or quote not one ASCII character other than NUL, CR or LF, or both equal. | Choose another delimiter (CLI). |
| "Choose a file or use the sample first." | No file was selected. | Choose a file or click **Use sample**. |
| "Operation cancelled" / "Operation timed out; worker terminated" | **Cancel** was clicked, or the job took over 60 seconds. | Run again, or use a smaller file. |

Error positions are byte offsets in the input (BOM included); the page shows them as "(at byte N)".

## Privacy and offline use

The file is read and processed in a Web Worker on your device; it is never uploaded. The server only delivers static files, and the tool makes no requests with your data, uses no cookies or analytics and loads nothing from third-party sites. Nothing is stored. The page and its WASM module are fetched from the server on first use; after that the module keeps working without a network until the page is closed, but reloading needs the server.

## Known limitations

- Input must be UTF-8; other encodings are not detected.
- The dialect is not sniffed: you choose the delimiter. The page offers comma, semicolon, tab and pipe and always uses `"` as quote; the CLI accepts any ASCII delimiter and quote.
- JSON values are always strings; numbers and booleans are not typed.
- Spreadsheet-safe export changes the data and protects only against common formula prefixes, not every application.
- CSV/TSV output always uses `"` as the quote character, and the output delimiter cannot be `"`.

## See also

- [Convert image](../image-convert/TOOL.md)
- [QR code generator](../qr-code/TOOL.md)
- [API reference: csv module](../../docs/API.md#csv010)
- [API reference: errors](../../docs/API.md#errors)
- [API reference: CLI exit codes](../../docs/API.md#cli-exit-codes)
