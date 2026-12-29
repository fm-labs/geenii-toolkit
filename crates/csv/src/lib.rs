//! CSV/TSV inspection, paginated preview, conversion to JSON and re-delimiting.
//!
//! Input is UTF-8 text (convert legacy encodings with the `encoding` module first). The
//! dialect is always explicit (delimiter, quote, header): nothing is sniffed. Records are
//! read one at a time; only what an operation returns is kept in memory.
use csv::{QuoteStyle, ReaderBuilder, StringRecord, Terminator, WriterBuilder};
use std::collections::HashSet;
use toolkit_common::{
    check_input, ToolkitError, CSV_MAX_COLUMNS, CSV_MAX_INPUT, CSV_MAX_OUTPUT, CSV_MAX_PREVIEW,
    CSV_MAX_ROWS,
};

const BOM: &[u8] = b"\xEF\xBB\xBF";
const SAMPLES: usize = 3;
const SAMPLE_CHARS: usize = 100;
const MAX_WARNINGS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadOptions {
    pub delimiter: u8,
    pub quote: u8,
    pub has_header: bool,
    pub flexible: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            delimiter: b',',
            quote: b'"',
            has_header: true,
            flexible: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnInfo {
    pub name: String,
    pub filled: u32,
    pub max_length: u32,
    pub samples: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableInfo {
    pub bom: bool,
    pub headers: Vec<String>,
    pub rows: u32,
    pub columns: u32,
    pub min_columns: u32,
    pub ragged_rows: u32,
    pub formula_cells: u32,
    pub column_stats: Vec<ColumnInfo>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub index: u32,
    pub line: u32,
    pub fields: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TablePage {
    pub headers: Vec<String>,
    pub start: u32,
    pub total: u32,
    pub rows: Vec<Row>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderNames {
    Reject,
    Rename,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsonOptions {
    pub pretty: bool,
    pub header_names: HeaderNames,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quoting {
    Necessary,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteOptions {
    pub delimiter: u8,
    pub quote_style: Quoting,
    pub line_ending: LineEnding,
    pub formula_safe: bool,
    pub write_bom: bool,
}

impl Default for WriteOptions {
    fn default() -> Self {
        Self {
            delimiter: b',',
            quote_style: Quoting::Necessary,
            line_ending: LineEnding::Lf,
            formula_safe: false,
            write_bom: false,
        }
    }
}

fn check_byte(what: &str, b: u8) -> Result<(), ToolkitError> {
    if b == 0 || b >= 0x80 || b == b'\r' || b == b'\n' {
        return Err(ToolkitError::invalid(format!(
            "The {what} must be one ASCII character other than NUL, CR or LF (got byte {b})"
        )));
    }
    Ok(())
}

fn check_read(o: &ReadOptions) -> Result<(), ToolkitError> {
    check_byte("delimiter", o.delimiter)?;
    check_byte("quote character", o.quote)?;
    if o.delimiter == o.quote {
        return Err(ToolkitError::invalid(
            "The delimiter and the quote character must differ",
        ));
    }
    Ok(())
}

/// One parsed record. `number` counts every record (the header too) from 0;
/// `offset` is the byte offset of its start in the original input (BOM included).
struct Record<'a> {
    number: usize,
    line: u32,
    offset: usize,
    fields: &'a StringRecord,
}

impl Record<'_> {
    fn describe(&self) -> String {
        format!("Record {} (line {})", self.number + 1, self.line)
    }
}

struct Scan {
    bom: bool,
    /// Offset of the opening quote of a quoted field that runs to the end of the input.
    unclosed_quote: Option<usize>,
}

impl Scan {
    fn require_closed_quotes(&self) -> Result<(), ToolkitError> {
        match self.unclosed_quote {
            Some(at) => Err(ToolkitError::malformed(
                "A quoted field is never closed; it would run to the end of the input",
            )
            .at(at)),
            None => Ok(()),
        }
    }
}

/// Validates the input, then calls `visit` for every record (empty lines are skipped).
fn scan(
    input: &[u8],
    o: &ReadOptions,
    mut visit: impl FnMut(&Record) -> Result<(), ToolkitError>,
) -> Result<Scan, ToolkitError> {
    check_input(input.len(), CSV_MAX_INPUT)?;
    check_read(o)?;
    if let Err(e) = std::str::from_utf8(input) {
        return Err(ToolkitError::malformed(
            "The input is not valid UTF-8; convert it from its encoding to UTF-8 first",
        )
        .at(e.valid_up_to()));
    }
    let bom = input.starts_with(BOM);
    let base = if bom { BOM.len() } else { 0 };
    let body = &input[base..];
    let mut reader = ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(o.delimiter)
        .quote(o.quote)
        .from_reader(body);
    let max_records = CSV_MAX_ROWS + usize::from(o.has_header);
    let mut record = StringRecord::new();
    let mut number = 0usize;
    let mut last_start = None;
    loop {
        match reader.read_record(&mut record) {
            Ok(false) => break,
            Ok(true) => {}
            Err(e) => {
                let offset = e.position().map(|p| base + p.byte() as usize);
                let err = ToolkitError::malformed(format!("The CSV could not be read: {e}"));
                return Err(match offset {
                    Some(at) => err.at(at),
                    None => err,
                });
            }
        }
        let (mut start, mut line) = record
            .position()
            .map(|p| (p.byte() as usize, p.line()))
            .unwrap_or((0, 1));
        // The position is taken before csv-core skips empty lines; no record starts with
        // CR or LF, so step over them to the record's first byte.
        while let Some(&b) = body.get(start).filter(|b| matches!(b, b'\r' | b'\n')) {
            line += u64::from(b == b'\n');
            start += 1;
        }
        let offset = base + start;
        let current = Record {
            number,
            line: u32::try_from(line).unwrap_or(u32::MAX),
            offset,
            fields: &record,
        };
        if number >= max_records {
            return Err(
                ToolkitError::limit(format!("More than {CSV_MAX_ROWS} data records")).at(offset),
            );
        }
        if record.len() > CSV_MAX_COLUMNS {
            return Err(ToolkitError::limit(format!(
                "{} has {} fields; maximum is {CSV_MAX_COLUMNS}",
                current.describe(),
                record.len()
            ))
            .at(offset));
        }
        visit(&current)?;
        number += 1;
        last_start = Some(start);
    }
    let unclosed_quote = last_start
        .and_then(|start| unclosed_quote(&body[start..], o))
        .map(|at| base + last_start.unwrap_or(0) + at);
    Ok(Scan {
        bom,
        unclosed_quote,
    })
}

/// csv-core accepts a quoted field without a closing quote (it runs to the end of the
/// input). Replays its quoting rules over the last record to find that case.
fn unclosed_quote(tail: &[u8], o: &ReadOptions) -> Option<usize> {
    let (q, d) = (o.quote, o.delimiter);
    let mut field_start = true;
    let mut open = None;
    let mut i = 0;
    while i < tail.len() {
        let b = tail[i];
        if open.is_some() {
            if b == q {
                if tail.get(i + 1) == Some(&q) {
                    i += 2;
                    continue;
                }
                open = None;
            }
        } else if field_start && b == q {
            open = Some(i);
            field_start = false;
        } else {
            field_start = b == d || b == b'\n' || b == b'\r';
        }
        i += 1;
    }
    open
}

/// Rejects a record whose width differs from the first record's, unless flexible.
fn check_width(
    o: &ReadOptions,
    expected: &mut Option<usize>,
    r: &Record,
) -> Result<(), ToolkitError> {
    let width = r.fields.len();
    match *expected {
        None => *expected = Some(width),
        Some(e) if e != width && !o.flexible => {
            return Err(ToolkitError::malformed(format!(
                "{} has {width} fields but the first record has {e}; allow ragged rows (flexible) to accept it",
                r.describe()
            ))
            .at(r.offset));
        }
        _ => {}
    }
    Ok(())
}

fn strings(r: &StringRecord) -> Vec<String> {
    r.iter().map(str::to_owned).collect()
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Plain decimal number: optional sign, digits, optional fraction.
fn is_number(s: &str) -> bool {
    let s = s.strip_prefix(['+', '-']).unwrap_or(s);
    let (int, frac) = match s.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (s, None),
    };
    let digits = |p: &str| p.bytes().all(|b| b.is_ascii_digit());
    match frac {
        None => !int.is_empty() && digits(int),
        Some(f) => (!int.is_empty() || !f.is_empty()) && digits(int) && digits(f),
    }
}

/// A cell a spreadsheet app may evaluate as a formula (OWASP CSV injection prefixes).
pub fn is_formula_like(s: &str) -> bool {
    matches!(
        s.as_bytes().first(),
        Some(b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r')
    ) && !is_number(s)
}

fn truncate(s: &str, chars: usize) -> String {
    match s.char_indices().nth(chars) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.to_owned(),
    }
}

pub fn inspect(input: &[u8], o: &ReadOptions) -> Result<TableInfo, ToolkitError> {
    let mut info = TableInfo {
        bom: false,
        headers: Vec::new(),
        rows: 0,
        columns: 0,
        min_columns: 0,
        ragged_rows: 0,
        formula_cells: 0,
        column_stats: Vec::new(),
        warnings: Vec::new(),
    };
    let mut first_width = None;
    let mut min = usize::MAX;
    let s = scan(input, o, |r| {
        let width = r.fields.len();
        info.columns = info.columns.max(to_u32(width));
        min = min.min(width);
        let first = *first_width.get_or_insert(width);
        if r.number == 0 && o.has_header {
            info.headers = strings(r.fields);
            return Ok(());
        }
        info.rows += 1;
        if width != first {
            info.ragged_rows += 1;
        }
        if info.column_stats.len() < width {
            info.column_stats.resize_with(width, || ColumnInfo {
                name: String::new(),
                filled: 0,
                max_length: 0,
                samples: Vec::new(),
            });
        }
        for (value, column) in r.fields.iter().zip(info.column_stats.iter_mut()) {
            if value.is_empty() {
                continue;
            }
            column.filled += 1;
            column.max_length = column.max_length.max(to_u32(value.chars().count()));
            if column.samples.len() < SAMPLES {
                let sample = truncate(value, SAMPLE_CHARS);
                if !column.samples.contains(&sample) {
                    column.samples.push(sample);
                }
            }
            if is_formula_like(value) {
                info.formula_cells += 1;
            }
        }
        Ok(())
    })?;
    info.bom = s.bom;
    info.min_columns = if min == usize::MAX { 0 } else { to_u32(min) };
    if info.column_stats.len() < info.headers.len() {
        info.column_stats
            .resize_with(info.headers.len(), || ColumnInfo {
                name: String::new(),
                filled: 0,
                max_length: 0,
                samples: Vec::new(),
            });
    }
    for (column, name) in info.column_stats.iter_mut().zip(&info.headers) {
        column.name = name.clone();
    }

    let mut warnings = Vec::new();
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for (i, name) in info.headers.iter().enumerate() {
        if name.is_empty() {
            warnings.push(format!("Column {} has an empty name", i + 1));
        } else if let Some((_, first)) = seen.iter().find(|(n, _)| *n == name) {
            warnings.push(format!(
                "Column {} repeats the name \"{}\" of column {}",
                i + 1,
                truncate(name, SAMPLE_CHARS),
                first + 1
            ));
        } else {
            seen.push((name, i));
        }
    }
    if info.ragged_rows > 0 {
        warnings.push(format!(
            "{} rows have a different number of fields than the first record ({}); \
             allow ragged rows (flexible) to preview or convert them",
            info.ragged_rows,
            first_width.unwrap_or(0)
        ));
    }
    if let Some(at) = s.unclosed_quote {
        warnings.push(format!(
            "The quoted field starting at byte {at} is never closed; it runs to the end of the input"
        ));
    }
    if info.formula_cells > 0 {
        warnings.push(format!(
            "{} cells start with =, +, -, @, tab or CR; spreadsheet apps may run them as \
             formulas (use the formula-safe export)",
            info.formula_cells
        ));
    }
    if warnings.len() > MAX_WARNINGS {
        let more = warnings.len() - (MAX_WARNINGS - 1);
        warnings.truncate(MAX_WARNINGS - 1);
        warnings.push(format!("… and {more} more warnings"));
    }
    info.warnings = warnings;
    Ok(info)
}

pub fn preview(
    input: &[u8],
    o: &ReadOptions,
    start: u32,
    max_rows: u32,
) -> Result<TablePage, ToolkitError> {
    if max_rows == 0 || max_rows > CSV_MAX_PREVIEW {
        return Err(ToolkitError::invalid(format!(
            "max-rows must be from 1 to {CSV_MAX_PREVIEW}"
        )));
    }
    let end = u64::from(start) + u64::from(max_rows);
    let mut page = TablePage {
        headers: Vec::new(),
        start,
        total: 0,
        rows: Vec::new(),
    };
    let mut width = None;
    let s = scan(input, o, |r| {
        check_width(o, &mut width, r)?;
        if r.number == 0 && o.has_header {
            page.headers = strings(r.fields);
            return Ok(());
        }
        let index = page.total;
        page.total += 1;
        if u64::from(index) >= u64::from(start) && u64::from(index) < end {
            page.rows.push(Row {
                index,
                line: r.line,
                fields: strings(r.fields),
            });
        }
        Ok(())
    })?;
    s.require_closed_quotes()?;
    Ok(page)
}

fn json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Object keys for to-json, in column order.
fn header_keys(
    headers: &[String],
    policy: HeaderNames,
    offset: usize,
) -> Result<Vec<String>, ToolkitError> {
    let mut keys: Vec<String> = Vec::with_capacity(headers.len());
    let mut seen = HashSet::new();
    for (i, name) in headers.iter().enumerate() {
        let base = if name.is_empty() {
            if policy == HeaderNames::Reject {
                return Err(ToolkitError::malformed(format!(
                    "Column {} has an empty name; rename empty and repeated names to convert",
                    i + 1
                ))
                .at(offset));
            }
            format!("column_{}", i + 1)
        } else {
            name.clone()
        };
        let key = if seen.contains(&base) {
            if policy == HeaderNames::Reject {
                return Err(ToolkitError::malformed(format!(
                    "Column {} repeats the name \"{}\"; rename empty and repeated names to convert",
                    i + 1,
                    truncate(name, SAMPLE_CHARS)
                ))
                .at(offset));
            }
            (2..)
                .map(|k| format!("{base}_{k}"))
                .find(|k| !seen.contains(k))
                .unwrap_or_default()
        } else {
            base
        };
        seen.insert(key.clone());
        keys.push(key);
    }
    Ok(keys)
}

fn check_output(len: usize) -> Result<(), ToolkitError> {
    if len > CSV_MAX_OUTPUT {
        return Err(ToolkitError::limit(format!(
            "Output exceeds {CSV_MAX_OUTPUT} bytes"
        )));
    }
    Ok(())
}

pub fn to_json(input: &[u8], o: &ReadOptions, j: &JsonOptions) -> Result<String, ToolkitError> {
    let mut out = String::from("[");
    let mut keys: Option<Vec<String>> = None;
    let mut width = None;
    let mut rows = 0usize;
    let (nl, indent, inner, colon) = if j.pretty {
        ("\n", "  ", "    ", ": ")
    } else {
        ("", "", "", ":")
    };
    let s = scan(input, o, |r| {
        check_width(o, &mut width, r)?;
        if r.number == 0 && o.has_header {
            keys = Some(header_keys(&strings(r.fields), j.header_names, r.offset)?);
            return Ok(());
        }
        out.push_str(if rows == 0 {
            nl
        } else if j.pretty {
            ",\n"
        } else {
            ","
        });
        out.push_str(indent);
        rows += 1;
        match &keys {
            None => {
                out.push('[');
                for (i, value) in r.fields.iter().enumerate() {
                    if i > 0 {
                        out.push_str(if j.pretty { ", " } else { "," });
                    }
                    json_string(&mut out, value);
                }
                out.push(']');
            }
            Some(keys) => {
                if r.fields.len() > keys.len() {
                    return Err(ToolkitError::malformed(format!(
                        "{} has {} fields but the header has {}",
                        r.describe(),
                        r.fields.len(),
                        keys.len()
                    ))
                    .at(r.offset));
                }
                if keys.is_empty() {
                    out.push_str("{}");
                } else {
                    out.push('{');
                    for (i, key) in keys.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        out.push_str(nl);
                        out.push_str(inner);
                        json_string(&mut out, key);
                        out.push_str(colon);
                        match r.fields.get(i) {
                            Some(value) => json_string(&mut out, value),
                            None => out.push_str("null"),
                        }
                    }
                    out.push_str(nl);
                    out.push_str(indent);
                    out.push('}');
                }
            }
        }
        check_output(out.len())
    })?;
    s.require_closed_quotes()?;
    if rows > 0 {
        out.push_str(nl);
    }
    out.push(']');
    check_output(out.len())?;
    Ok(out)
}

pub fn convert(input: &[u8], o: &ReadOptions, w: &WriteOptions) -> Result<Vec<u8>, ToolkitError> {
    check_byte("output delimiter", w.delimiter)?;
    if w.delimiter == b'"' {
        return Err(ToolkitError::invalid(
            "The output delimiter cannot be '\"' (the output quote character)",
        ));
    }
    let mut writer = WriterBuilder::new()
        .delimiter(w.delimiter)
        .quote(b'"')
        .double_quote(true)
        .flexible(true)
        .quote_style(match w.quote_style {
            Quoting::Necessary => QuoteStyle::Necessary,
            Quoting::Always => QuoteStyle::Always,
        })
        .terminator(match w.line_ending {
            LineEnding::Lf => Terminator::Any(b'\n'),
            LineEnding::Crlf => Terminator::CRLF,
        })
        .from_writer(if w.write_bom {
            BOM.to_vec()
        } else {
            Vec::new()
        });
    let mut width = None;
    let mut cells: Vec<String> = Vec::new();
    let s = scan(input, o, |r| {
        check_width(o, &mut width, r)?;
        cells.clear();
        for value in r.fields.iter() {
            if w.formula_safe && is_formula_like(value) {
                cells.push(format!("'{value}"));
            } else {
                cells.push(value.to_owned());
            }
        }
        writer
            .write_record(&cells)
            .map_err(|e| ToolkitError::internal(format!("CSV writer failed: {e}")))?;
        check_output(writer.get_ref().len())
    })?;
    s.require_closed_quotes()?;
    let out = writer
        .into_inner()
        .map_err(|e| ToolkitError::internal(format!("CSV writer failed: {e}")))?;
    check_output(out.len())?;
    Ok(out)
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "csv" });
    use exports::api::{
        ColumnInfo, Guest, HeaderNames, JsonOptions, LineEnding, QuoteStyle, ReadOptions, Row,
        TableInfo, TablePage, ToolkitError, WriteOptions,
    };
    toolkit_common::wit_error!(exports::api);

    fn read(o: ReadOptions) -> super::ReadOptions {
        super::ReadOptions {
            delimiter: o.delimiter,
            quote: o.quote,
            has_header: o.has_header,
            flexible: o.flexible,
        }
    }

    struct Component;
    impl Guest for Component {
        fn inspect(input: Vec<u8>, options: ReadOptions) -> Result<TableInfo, ToolkitError> {
            let i = super::inspect(&input, &read(options))?;
            Ok(TableInfo {
                bom: i.bom,
                headers: i.headers,
                rows: i.rows,
                columns: i.columns,
                min_columns: i.min_columns,
                ragged_rows: i.ragged_rows,
                formula_cells: i.formula_cells,
                column_stats: i
                    .column_stats
                    .into_iter()
                    .map(|c| ColumnInfo {
                        name: c.name,
                        filled: c.filled,
                        max_length: c.max_length,
                        samples: c.samples,
                    })
                    .collect(),
                warnings: i.warnings,
            })
        }
        fn preview(
            input: Vec<u8>,
            options: ReadOptions,
            start: u32,
            max_rows: u32,
        ) -> Result<TablePage, ToolkitError> {
            let p = super::preview(&input, &read(options), start, max_rows)?;
            Ok(TablePage {
                headers: p.headers,
                start: p.start,
                total: p.total,
                rows: p
                    .rows
                    .into_iter()
                    .map(|r| Row {
                        index: r.index,
                        line: r.line,
                        fields: r.fields,
                    })
                    .collect(),
            })
        }
        fn to_json(
            input: Vec<u8>,
            options: ReadOptions,
            json: JsonOptions,
        ) -> Result<String, ToolkitError> {
            Ok(super::to_json(
                &input,
                &read(options),
                &super::JsonOptions {
                    pretty: json.pretty,
                    header_names: match json.header_names {
                        HeaderNames::Reject => super::HeaderNames::Reject,
                        HeaderNames::Rename => super::HeaderNames::Rename,
                    },
                },
            )?)
        }
        fn convert(
            input: Vec<u8>,
            options: ReadOptions,
            output: WriteOptions,
        ) -> Result<Vec<u8>, ToolkitError> {
            Ok(super::convert(
                &input,
                &read(options),
                &super::WriteOptions {
                    delimiter: output.delimiter,
                    quote_style: match output.quote_style {
                        QuoteStyle::Necessary => super::Quoting::Necessary,
                        QuoteStyle::Always => super::Quoting::Always,
                    },
                    line_ending: match output.line_ending {
                        LineEnding::Lf => super::LineEnding::Lf,
                        LineEnding::Crlf => super::LineEnding::Crlf,
                    },
                    formula_safe: output.formula_safe,
                    write_bom: output.write_bom,
                },
            )?)
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;
    use toolkit_common::ErrorCode;

    const R: ReadOptions = ReadOptions {
        delimiter: b',',
        quote: b'"',
        has_header: true,
        flexible: false,
    };
    const NO_HEADER: ReadOptions = ReadOptions {
        has_header: false,
        ..R
    };
    const FLEX: ReadOptions = ReadOptions {
        flexible: true,
        ..R
    };
    const COMPACT: JsonOptions = JsonOptions {
        pretty: false,
        header_names: HeaderNames::Reject,
    };
    const RENAME: JsonOptions = JsonOptions {
        pretty: false,
        header_names: HeaderNames::Rename,
    };

    fn json(input: &str, o: ReadOptions, j: JsonOptions) -> Result<String, ToolkitError> {
        to_json(input.as_bytes(), &o, &j)
    }
    fn conv(input: &str, o: ReadOptions, w: WriteOptions) -> String {
        String::from_utf8(convert(input.as_bytes(), &o, &w).unwrap()).unwrap()
    }

    #[test]
    fn quoted_delimiters_newlines_and_escaped_quotes() {
        let input = "name,note\n\"Doe, Jane\",\"said \"\"hi\"\"\nthen left\"\n";
        assert_eq!(
            json(input, R, COMPACT).unwrap(),
            r#"[{"name":"Doe, Jane","note":"said \"hi\"\nthen left"}]"#
        );
        let p = preview(input.as_bytes(), &R, 0, 10).unwrap();
        assert_eq!(p.headers, ["name", "note"]);
        assert_eq!(p.total, 1);
        assert_eq!(p.rows[0].line, 2);
        assert_eq!(p.rows[0].fields[1], "said \"hi\"\nthen left");
        // Round trip keeps the data; quotes only where necessary.
        assert_eq!(conv(input, R, WriteOptions::default()), input);
    }

    #[test]
    fn no_header_arrays_and_pretty_output() {
        assert_eq!(
            json("a,b\nc,d", NO_HEADER, COMPACT).unwrap(),
            r#"[["a","b"],["c","d"]]"#
        );
        let pretty = JsonOptions {
            pretty: true,
            ..COMPACT
        };
        assert_eq!(
            json("a,b\nc,d", NO_HEADER, pretty).unwrap(),
            "[\n  [\"a\", \"b\"],\n  [\"c\", \"d\"]\n]"
        );
        assert_eq!(
            json("k,v\n1,2\n", R, pretty).unwrap(),
            "[\n  {\n    \"k\": \"1\",\n    \"v\": \"2\"\n  }\n]"
        );
        assert_eq!(json("", R, pretty).unwrap(), "[]");
        assert_eq!(json("only,header\n", R, COMPACT).unwrap(), "[]");
    }

    #[test]
    fn json_escapes_control_characters() {
        assert_eq!(
            json("\"a\\\u{1}\tb\u{c}\"", NO_HEADER, COMPACT).unwrap(),
            r#"[["a\\\u0001\tb\f"]]"#
        );
    }

    #[test]
    fn bom_is_skipped_and_reported() {
        let input = "\u{feff}id,x\n1,2\n";
        let info = inspect(input.as_bytes(), &R).unwrap();
        assert!(info.bom);
        assert_eq!(info.headers, ["id", "x"]);
        assert_eq!(json(input, R, COMPACT).unwrap(), r#"[{"id":"1","x":"2"}]"#);
        // Error offsets count the BOM.
        let e = preview("\u{feff}a,b\n1\n".as_bytes(), &R, 0, 5).unwrap_err();
        assert_eq!(e.offset, Some(7));
    }

    #[test]
    fn ragged_rows_strict_and_flexible() {
        let input = "a,b,c\n1,2,3\n4,5\n6,7,8,9\n";
        let e = preview(input.as_bytes(), &R, 0, 10).unwrap_err();
        assert_eq!(e.code, ErrorCode::MalformedData);
        assert_eq!(e.offset, Some(12));
        assert!(
            e.message.contains("Record 3 (line 3) has 2 fields"),
            "{}",
            e.message
        );
        let p = preview(input.as_bytes(), &FLEX, 0, 10).unwrap();
        assert_eq!(p.rows.len(), 3);
        // Short rows get null, long rows are rejected even when flexible.
        let e = json(input, FLEX, COMPACT).unwrap_err();
        assert!(
            e.message.contains("has 4 fields but the header has 3"),
            "{}",
            e.message
        );
        assert_eq!(
            json("a,b,c\n1,2\n", FLEX, COMPACT).unwrap(),
            r#"[{"a":"1","b":"2","c":null}]"#
        );
        let info = inspect(input.as_bytes(), &R).unwrap();
        assert_eq!(
            (info.columns, info.min_columns, info.ragged_rows),
            (4, 2, 2)
        );
        assert!(info.warnings.iter().any(|w| w.starts_with("2 rows")));
        assert_eq!(conv("a,b\n1\n", FLEX, WriteOptions::default()), "a,b\n1\n");
    }

    #[test]
    fn duplicate_and_blank_headers() {
        let input = "a,,a,a_2\n1,2,3,4\n";
        let e = json(input, R, COMPACT).unwrap_err();
        assert_eq!(e.code, ErrorCode::MalformedData);
        assert!(
            e.message.contains("Column 2 has an empty name"),
            "{}",
            e.message
        );
        assert_eq!(
            json("a,b,a\n1,2,3", R, COMPACT).unwrap_err().message,
            "Column 3 repeats the name \"a\"; rename empty and repeated names to convert"
        );
        assert_eq!(
            json(input, R, RENAME).unwrap(),
            r#"[{"a":"1","column_2":"2","a_2":"3","a_2_2":"4"}]"#
        );
        let info = inspect(input.as_bytes(), &R).unwrap();
        assert_eq!(
            info.warnings[..2],
            [
                "Column 2 has an empty name".to_owned(),
                "Column 3 repeats the name \"a\" of column 1".to_owned()
            ]
        );
    }

    #[test]
    fn invalid_utf8_reports_offset() {
        let e = inspect(b"ok,\xff\n", &R).unwrap_err();
        assert_eq!(e.code, ErrorCode::MalformedData);
        assert_eq!(e.offset, Some(3));
    }

    #[test]
    fn unclosed_quote() {
        let input = "a,b\n1,\"open\n2,3\n";
        let info = inspect(input.as_bytes(), &R).unwrap();
        assert!(
            info.warnings.iter().any(|w| w.contains("byte 6")),
            "{:?}",
            info.warnings
        );
        let e = to_json(input.as_bytes(), &R, &COMPACT).unwrap_err();
        assert_eq!((e.code, e.offset), (ErrorCode::MalformedData, Some(6)));
        // Doubled quotes and quotes inside unquoted fields are not "open".
        for ok in ["a,b\n\"x\"\"\",y\n", "a,b\n5\" pipe,y\n", "a,b\n\"x\"y,z"] {
            assert!(
                inspect(ok.as_bytes(), &R).unwrap().warnings.is_empty(),
                "{ok}"
            );
            assert!(to_json(ok.as_bytes(), &R, &COMPACT).is_ok(), "{ok}");
        }
    }

    #[test]
    fn formula_safe_export() {
        let input = "a,b,c,d\n=SUM(A1),-5,+1.5,@x\n-,\tx,plain,-2+3\n";
        let safe = WriteOptions {
            formula_safe: true,
            ..WriteOptions::default()
        };
        assert_eq!(
            conv(input, R, safe),
            "a,b,c,d\n'=SUM(A1),-5,+1.5,'@x\n'-,'\tx,plain,'-2+3\n"
        );
        // Off by default: data unchanged.
        assert_eq!(conv(input, R, WriteOptions::default()), input);
        assert_eq!(inspect(input.as_bytes(), &R).unwrap().formula_cells, 5);
        assert!(is_number("12") && is_number("-0.5") && is_number(".5") && !is_number("-"));
    }

    #[test]
    fn convert_options() {
        let input = "a;b\n\"x;y\";2\n";
        let semi = ReadOptions {
            delimiter: b';',
            ..R
        };
        assert_eq!(
            conv(
                input,
                semi,
                WriteOptions {
                    delimiter: b'\t',
                    ..WriteOptions::default()
                }
            ),
            "a\tb\nx;y\t2\n"
        );
        let out = convert(
            input.as_bytes(),
            &semi,
            &WriteOptions {
                quote_style: Quoting::Always,
                line_ending: LineEnding::Crlf,
                write_bom: true,
                ..WriteOptions::default()
            },
        )
        .unwrap();
        assert_eq!(out, b"\xEF\xBB\xBF\"a\",\"b\"\r\n\"x;y\",\"2\"\r\n");
        // Custom quote character in the input.
        let single = ReadOptions { quote: b'\'', ..R };
        assert_eq!(
            json("a\n'x,''y'''\n", single, COMPACT).unwrap(),
            r#"[{"a":"x,'y'"}]"#
        );
        // Deterministic.
        assert_eq!(
            convert(input.as_bytes(), &semi, &WriteOptions::default()),
            convert(input.as_bytes(), &semi, &WriteOptions::default())
        );
    }

    #[test]
    fn options_are_validated() {
        for (d, q) in [
            (0, b'"'),
            (b'\n', b'"'),
            (b'\r', b'"'),
            (0xe9, b'"'),
            (b',', b','),
        ] {
            let o = ReadOptions {
                delimiter: d,
                quote: q,
                ..R
            };
            assert_eq!(inspect(b"a", &o).unwrap_err().code, ErrorCode::InvalidInput);
        }
        let w = WriteOptions {
            delimiter: b'"',
            ..WriteOptions::default()
        };
        assert_eq!(
            convert(b"a", &R, &w).unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            preview(b"a", &R, 0, 0).unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            preview(b"a", &R, 0, 501).unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn preview_pages_and_empty_lines() {
        let mut input = String::from("n\n");
        for i in 0..25 {
            input.push_str(&format!("{i}\n\n"));
        }
        let p = preview(input.as_bytes(), &R, 20, 10).unwrap();
        assert_eq!(p.total, 25);
        assert_eq!(p.rows.len(), 5);
        assert_eq!((p.rows[0].index, p.rows[0].line), (20, 42));
        assert_eq!(p.rows[0].fields, ["20"]);
        assert!(preview(input.as_bytes(), &R, u32::MAX, 500)
            .unwrap()
            .rows
            .is_empty());
        let none = preview(b"", &R, 0, 5).unwrap();
        assert_eq!((none.total, none.headers.len()), (0, 0));
    }

    #[test]
    fn inspect_columns() {
        let long = "é".repeat(150);
        let input = format!("id,name,empty\n1,ann,\n2,{long},\n3,ann,\n4,bob,\n5,cy,\n");
        let info = inspect(input.as_bytes(), &R).unwrap();
        assert_eq!((info.rows, info.columns, info.min_columns), (5, 3, 3));
        let name = &info.column_stats[1];
        assert_eq!(
            (name.name.as_str(), name.filled, name.max_length),
            ("name", 5, 150)
        );
        assert_eq!(name.samples.len(), 3);
        assert_eq!(name.samples[1].chars().count(), 101);
        assert_eq!(info.column_stats[2].filled, 0);
        assert!(info.warnings.is_empty());
        let empty = inspect(b"", &NO_HEADER).unwrap();
        assert_eq!((empty.rows, empty.columns, empty.min_columns), (0, 0, 0));
    }

    #[test]
    fn large_single_field_and_limits() {
        let big = format!("h\n\"{}\"\n", "x\n".repeat(4 * 1024 * 1024));
        let p = preview(big.as_bytes(), &R, 0, 1).unwrap();
        assert_eq!(p.rows[0].fields[0].len(), 8 * 1024 * 1024);
        let too_big = vec![b'a'; CSV_MAX_INPUT + 1];
        assert_eq!(
            inspect(&too_big, &R).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
        let wide = ",".repeat(CSV_MAX_COLUMNS);
        let e = inspect(wide.as_bytes(), &R).unwrap_err();
        assert_eq!(e.code, ErrorCode::LimitExceeded);
        // 1,000,001 data rows ("1\n" each) is within the byte cap but over the row cap.
        let rows = "1\n".repeat(CSV_MAX_ROWS + 1);
        let e = inspect(rows.as_bytes(), &NO_HEADER).unwrap_err();
        assert_eq!(e.code, ErrorCode::LimitExceeded);
        assert!(inspect("1\n".repeat(CSV_MAX_ROWS).as_bytes(), &NO_HEADER).is_ok());
        // Output cap: JSON escapes expand control characters 6x.
        let ctl = "\u{1}".repeat(12 * 1024 * 1024);
        let e = json(&ctl, NO_HEADER, COMPACT).unwrap_err();
        assert_eq!(e.code, ErrorCode::LimitExceeded);
    }
}
