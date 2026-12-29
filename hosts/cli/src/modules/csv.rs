use super::prelude::*;
use toolkit_common::CSV_MAX_INPUT;

pub const VERSION: &str = "0.1.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/csv/wit", world: "csv" });
}
use bind::exports::api;

/// "," / ";" / "|" / any one ASCII character, or the names comma, semicolon, tab, pipe, space.
fn delimiter(s: &str) -> std::result::Result<u8, String> {
    match s {
        "comma" => Ok(b','),
        "semicolon" => Ok(b';'),
        "tab" | "\\t" => Ok(b'\t'),
        "pipe" => Ok(b'|'),
        "space" => Ok(b' '),
        _ if s.len() == 1 && s.is_ascii() => Ok(s.as_bytes()[0]),
        _ => Err("use one ASCII character or comma, semicolon, tab, pipe, space".into()),
    }
}

#[derive(clap::Args)]
pub struct Read {
    /// Field delimiter: one ASCII character, or comma, semicolon, tab, pipe, space.
    #[arg(short, long, default_value = ",", value_parser = delimiter)]
    delimiter: u8,
    /// Quote character (quotes inside quoted fields are doubled).
    #[arg(long, default_value = "\"", value_parser = delimiter)]
    quote: u8,
    /// The first record is data, not column names.
    #[arg(long)]
    no_header: bool,
    /// Accept records with a different number of fields than the first one.
    #[arg(long)]
    flexible: bool,
}

impl Read {
    fn options(&self) -> api::ReadOptions {
        api::ReadOptions {
            delimiter: self.delimiter,
            quote: self.quote,
            has_header: !self.no_header,
            flexible: self.flexible,
        }
    }
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Print headers, row and column counts, per-column samples and warnings as JSON.
    Inspect {
        input: PathBuf,
        #[command(flatten)]
        read: Read,
    },
    /// Print data rows START.. (at most --rows, 1..=500) as JSON with row indices and lines.
    Preview {
        input: PathBuf,
        #[command(flatten)]
        read: Read,
        #[arg(long, default_value_t = 0)]
        start: u32,
        #[arg(long, default_value_t = 20)]
        rows: u32,
    },
    /// Convert to JSON: objects keyed by header name, or arrays with --no-header. Values stay strings.
    ToJson {
        input: PathBuf,
        #[command(flatten)]
        read: Read,
        /// Indent with two spaces.
        #[arg(long)]
        pretty: bool,
        /// Name empty headers column_<n> and number repeated ones (<name>_2) instead of failing.
        #[arg(long)]
        rename_headers: bool,
        /// Output file (create-new) or "-" for stdout.
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
    /// Rewrite with another delimiter, quoting or line ending (e.g. CSV to TSV).
    Convert {
        input: PathBuf,
        #[command(flatten)]
        read: Read,
        /// Output delimiter (same names as --delimiter).
        #[arg(long, default_value = ",", value_parser = delimiter)]
        to_delimiter: u8,
        /// Quote every field (default: only where necessary).
        #[arg(long)]
        always_quote: bool,
        /// End lines with CRLF (default LF).
        #[arg(long)]
        crlf: bool,
        /// Prefix ' to cells starting with = + - @ tab CR (not plain numbers) so spreadsheet
        /// apps show them as text. Changes the data; not a guarantee for every application.
        #[arg(long)]
        formula_safe: bool,
        /// Start the output with a UTF-8 byte order mark.
        #[arg(long)]
        bom: bool,
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "csv", VERSION)?;
    let b = bind::Csv::instantiate(&mut s, &c, &l).map_err(packaging)?;
    let api = b.api();
    match cmd {
        Cmd::Inspect { input, read } => {
            let i = api
                .call_inspect(&mut s, &read_input(&input, CSV_MAX_INPUT)?, read.options())
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            let columns: Vec<_> = i
                .column_stats
                .iter()
                .map(|c| {
                    json!({
                        "name": c.name, "filled": c.filled, "maxLength": c.max_length, "samples": c.samples,
                    })
                })
                .collect();
            print_json(json!({
                "bom": i.bom, "headers": i.headers, "rows": i.rows, "columns": i.columns,
                "minColumns": i.min_columns, "raggedRows": i.ragged_rows, "formulaCells": i.formula_cells,
                "columnStats": columns, "warnings": i.warnings,
            }))?;
        }
        Cmd::Preview {
            input,
            read,
            start,
            rows,
        } => {
            let p = api
                .call_preview(
                    &mut s,
                    &read_input(&input, CSV_MAX_INPUT)?,
                    read.options(),
                    start,
                    rows,
                )
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            let rows: Vec<_> = p
                .rows
                .iter()
                .map(|r| json!({ "index": r.index, "line": r.line, "fields": r.fields }))
                .collect();
            print_json(json!({
                "headers": p.headers, "start": p.start, "total": p.total, "rows": rows,
            }))?;
        }
        Cmd::ToJson {
            input,
            read,
            pretty,
            rename_headers,
            output,
        } => {
            let options = api::JsonOptions {
                pretty,
                header_names: if rename_headers {
                    api::HeaderNames::Rename
                } else {
                    api::HeaderNames::Reject
                },
            };
            let text = api
                .call_to_json(
                    &mut s,
                    &read_input(&input, CSV_MAX_INPUT)?,
                    read.options(),
                    options,
                )
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, text.as_bytes())?;
        }
        Cmd::Convert {
            input,
            read,
            to_delimiter,
            always_quote,
            crlf,
            formula_safe,
            bom,
            output,
        } => {
            let options = api::WriteOptions {
                delimiter: to_delimiter,
                quote_style: if always_quote {
                    api::QuoteStyle::Always
                } else {
                    api::QuoteStyle::Necessary
                },
                line_ending: if crlf {
                    api::LineEnding::Crlf
                } else {
                    api::LineEnding::Lf
                },
                formula_safe,
                write_bom: bom,
            };
            let bytes = api
                .call_convert(
                    &mut s,
                    &read_input(&input, CSV_MAX_INPUT)?,
                    read.options(),
                    options,
                )
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, &bytes)?;
        }
    }
    Ok(Exit::Ok)
}
