use super::prelude::*;
use toolkit_common::{ENCODING_MAX_INPUT, TEXT_MAX_BYTES};

pub const VERSION: &str = "0.1.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/encoding/wit", world: "encoding" });
}
use bind::exports::api;

#[derive(Clone, Copy, ValueEnum)]
pub enum DecodePolicy {
    /// Malformed input is an error (exit 4).
    Strict,
    /// Each malformed sequence becomes U+FFFD (count reported on stderr).
    Replace,
}
#[derive(Clone, Copy, ValueEnum)]
pub enum Bom {
    /// A UTF-8/UTF-16 BOM overrides --from and is removed.
    Sniff,
    /// Remove a BOM only if it matches --from.
    Remove,
    /// No BOM handling.
    Keep,
}
#[derive(Clone, Copy, ValueEnum)]
pub enum EncodePolicy {
    /// Characters the target cannot represent are an error (exit 4).
    Strict,
    /// Replace them with "?".
    QuestionMark,
    /// Replace them with "&#NNNN;".
    HtmlReference,
}

#[derive(clap::Args)]
pub struct DecodeArgs {
    /// Source encoding label (WHATWG: e.g. utf-8, windows-1252, latin1, shift_jis, utf-16le).
    #[arg(long)]
    from: String,
    #[arg(
        long = "policy",
        id = "decode_policy",
        value_enum,
        default_value = "strict"
    )]
    policy: DecodePolicy,
    #[arg(long, value_enum, default_value = "sniff")]
    bom: Bom,
}
#[derive(clap::Args)]
pub struct EncodeArgs {
    /// Target encoding label.
    #[arg(long)]
    to: String,
    #[arg(
        long = "unmappable",
        id = "encode_policy",
        value_enum,
        default_value = "strict"
    )]
    policy: EncodePolicy,
    /// Write a byte-order mark (UTF-8 and UTF-16 only).
    #[arg(long)]
    write_bom: bool,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Decode bytes in a legacy or UTF-16 encoding to UTF-8.
    Decode {
        input: PathBuf,
        #[command(flatten)]
        decode: DecodeArgs,
        /// Output file (create-new) or "-" for stdout.
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
    /// Encode UTF-8 text into another encoding.
    Encode {
        input: PathBuf,
        #[command(flatten)]
        encode: EncodeArgs,
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
    /// Decode with --from, then encode with --to.
    Transcode {
        input: PathBuf,
        #[command(flatten)]
        decode: DecodeArgs,
        #[command(flatten)]
        encode: EncodeArgs,
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
    /// Byte-order mark and UTF-8 validity (no guessing of other encodings). JSON.
    Bom { input: PathBuf },
    /// Supported encodings (canonical names). JSON.
    List,
}

fn dopts(a: &DecodeArgs) -> api::DecodeOptions {
    api::DecodeOptions {
        policy: match a.policy {
            DecodePolicy::Strict => api::DecodePolicy::Strict,
            DecodePolicy::Replace => api::DecodePolicy::Replace,
        },
        bom: match a.bom {
            Bom::Sniff => api::BomHandling::Sniff,
            Bom::Remove => api::BomHandling::Remove,
            Bom::Keep => api::BomHandling::Keep,
        },
    }
}
fn eopts(a: &EncodeArgs) -> api::EncodeOptions {
    api::EncodeOptions {
        policy: match a.policy {
            EncodePolicy::Strict => api::EncodePolicy::Strict,
            EncodePolicy::QuestionMark => api::EncodePolicy::QuestionMark,
            EncodePolicy::HtmlReference => api::EncodePolicy::HtmlReference,
        },
        write_bom: a.write_bom,
    }
}
fn bom_name(b: api::BomKind) -> &'static str {
    match b {
        api::BomKind::Utf8 => "utf-8",
        api::BomKind::Utf16le => "utf-16le",
        api::BomKind::Utf16be => "utf-16be",
    }
}
fn warn_replacements(n: u32, what: &str) {
    if n > 0 {
        eprintln!("toolkit: warning: {n} {what} replaced");
    }
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "encoding", VERSION)?;
    let b = bind::Encoding::instantiate(&mut s, &c, &l).map_err(packaging)?;
    let api = b.api();
    match cmd {
        Cmd::Decode {
            input,
            decode,
            output,
        } => {
            let d = api
                .call_decode(
                    &mut s,
                    &read_input(&input, ENCODING_MAX_INPUT)?,
                    &decode.from,
                    dopts(&decode),
                )
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            warn_replacements(d.replacements, "malformed sequence(s)");
            write_output(&output, d.text.as_bytes())?;
        }
        Cmd::Encode {
            input,
            encode,
            output,
        } => {
            let text = read_text(&input, ENCODING_MAX_INPUT.max(TEXT_MAX_BYTES))?;
            let e = api
                .call_encode(&mut s, &text, &encode.to, eopts(&encode))
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            warn_replacements(e.replacements, "unmappable character(s)");
            write_output(&output, &e.bytes)?;
        }
        Cmd::Transcode {
            input,
            decode,
            encode,
            output,
        } => {
            let e = api
                .call_transcode(
                    &mut s,
                    &read_input(&input, ENCODING_MAX_INPUT)?,
                    &decode.from,
                    &encode.to,
                    dopts(&decode),
                    eopts(&encode),
                )
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            warn_replacements(e.replacements, "malformed or unmappable character(s)");
            write_output(&output, &e.bytes)?;
        }
        Cmd::Bom { input } => {
            let i = api
                .call_inspect_bom(&mut s, &read_input(&input, ENCODING_MAX_INPUT)?)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            print_json(json!({
                "bom": i.bom.map(bom_name), "bomLength": i.bom_length, "validUtf8": i.valid_utf8,
                "utf8ErrorOffset": i.utf8_error_offset, "asciiOnly": i.ascii_only,
            }))?;
        }
        Cmd::List => {
            let list = api.call_list_encodings(&mut s).map_err(trap)?;
            print_json(json!(list
                .iter()
                .map(|e| json!({"name": e.name, "canEncode": e.can_encode}))
                .collect::<Vec<_>>()))?;
        }
    }
    Ok(Exit::Ok)
}
