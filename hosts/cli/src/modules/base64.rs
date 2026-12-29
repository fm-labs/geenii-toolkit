use super::prelude::*;
use toolkit_common::BASE64_MAX_INPUT;

pub const VERSION: &str = "0.1.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/base64/wit", world: "base64" });
}
use bind::exports::api;

#[derive(Clone, Copy, ValueEnum)]
pub enum Alphabet {
    /// Either alphabet (not both mixed).
    Any,
    /// "+" and "/".
    Standard,
    /// "-" and "_".
    UrlSafe,
}
#[derive(Clone, Copy, ValueEnum)]
pub enum Padding {
    /// "=" padding may be absent; when present it must be exact.
    Optional,
    Required,
    Forbidden,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Encode a file ("-" reads stdin) as base64 text (no trailing newline).
    Encode {
        input: PathBuf,
        /// Use the URL- and filename-safe alphabet ("-", "_").
        #[arg(long)]
        url_safe: bool,
        /// Omit "=" padding.
        #[arg(long)]
        no_padding: bool,
        /// Break lines after N characters (76: MIME, 64: PEM); 0 = one line.
        #[arg(long, default_value_t = 0)]
        wrap: u32,
        /// Output file (create-new) or "-" for stdout.
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
    /// Decode base64 text to bytes. Whitespace and line breaks are skipped unless --strict-whitespace.
    Decode {
        input: PathBuf,
        #[arg(long, value_enum, default_value = "any")]
        alphabet: Alphabet,
        #[arg(long, value_enum, default_value = "optional")]
        padding: Padding,
        /// Reject whitespace instead of skipping it.
        #[arg(long)]
        strict_whitespace: bool,
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
    /// Encode a file as a "data:<media-type>;base64,..." URL.
    DataUrl {
        input: PathBuf,
        /// Media type such as image/png or "text/plain;charset=utf-8" (default application/octet-stream).
        #[arg(long, default_value = "")]
        media_type: String,
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
    /// Extract the bytes of a data: URL (base64 or percent-encoded).
    ParseDataUrl {
        input: PathBuf,
        /// Print {"mediaType", "base64", "bytes"} as JSON instead of writing the data.
        #[arg(long)]
        json: bool,
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "base64", VERSION)?;
    let b = bind::Base64::instantiate(&mut s, &c, &l).map_err(packaging)?;
    let api = b.api();
    match cmd {
        Cmd::Encode {
            input,
            url_safe,
            no_padding,
            wrap,
            output,
        } => {
            let options = api::EncodeOptions {
                alphabet: if url_safe {
                    api::Alphabet::UrlSafe
                } else {
                    api::Alphabet::Standard
                },
                padding: !no_padding,
                line_length: wrap,
            };
            let text = api
                .call_encode(&mut s, &read_input(&input, BASE64_MAX_INPUT)?, options)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, text.as_bytes())?;
        }
        Cmd::Decode {
            input,
            alphabet,
            padding,
            strict_whitespace,
            output,
        } => {
            let options = api::DecodeOptions {
                alphabet: match alphabet {
                    Alphabet::Any => api::DecodeAlphabet::Any,
                    Alphabet::Standard => api::DecodeAlphabet::Standard,
                    Alphabet::UrlSafe => api::DecodeAlphabet::UrlSafe,
                },
                padding: match padding {
                    Padding::Optional => api::PaddingPolicy::Optional,
                    Padding::Required => api::PaddingPolicy::Required,
                    Padding::Forbidden => api::PaddingPolicy::Forbidden,
                },
                ignore_whitespace: !strict_whitespace,
            };
            let d = api
                .call_decode(&mut s, &read_text(&input, BASE64_MAX_INPUT)?, options)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, &d.bytes)?;
        }
        Cmd::DataUrl {
            input,
            media_type,
            output,
        } => {
            let url = api
                .call_encode_data_url(&mut s, &read_input(&input, BASE64_MAX_INPUT)?, &media_type)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, url.as_bytes())?;
        }
        Cmd::ParseDataUrl {
            input,
            json,
            output,
        } => {
            let d = api
                .call_decode_data_url(&mut s, &read_text(&input, BASE64_MAX_INPUT)?)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            if json {
                print_json(json!({
                    "mediaType": d.media_type, "base64": d.base64, "bytes": d.bytes.len(),
                }))?;
            } else {
                write_output(&output, &d.bytes)?;
            }
        }
    }
    Ok(Exit::Ok)
}
