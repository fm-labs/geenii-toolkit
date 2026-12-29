use super::prelude::*;
use toolkit_common::TEXT_MAX_BYTES;

pub const VERSION: &str = "0.2.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/text/wit", world: "text" });
}
use bind::exports::api;

#[derive(Subcommand)]
pub enum Cmd {
    /// Analyze UTF-8 input ("-" reads stdin). JSON output.
    Analyze {
        input: PathBuf,
        #[arg(long, default_value_t = 10)]
        top: u32,
    },
    /// Unicode normalization; writes UTF-8 to stdout.
    Normalize {
        input: PathBuf,
        #[arg(long, value_enum, default_value = "nfc")]
        form: Form,
    },
}
#[derive(Clone, Copy, ValueEnum)]
pub enum Form {
    Nfc,
    Nfkc,
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "text", VERSION)?;
    let b = bind::Text::instantiate(&mut s, &c, &l).map_err(packaging)?;
    match cmd {
        Cmd::Analyze { input, top } => {
            let a = b
                .api()
                .call_analyze(&mut s, &read_text(&input, TEXT_MAX_BYTES)?, top)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            print_json(json!({
                "bytes": a.bytes, "scalars": a.scalars, "graphemes": a.graphemes,
                "words": a.words, "lines": a.lines, "uniqueWords": a.unique_words,
                "topWords": a.top_words.iter().map(|w| json!({"word": w.word, "count": w.count})).collect::<Vec<_>>(),
            }))?;
        }
        Cmd::Normalize { input, form } => {
            let form = match form {
                Form::Nfc => api::Normalization::Nfc,
                Form::Nfkc => api::Normalization::Nfkc,
            };
            let output = b
                .api()
                .call_normalize(&mut s, &read_text(&input, TEXT_MAX_BYTES)?, form)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            print_text(&output)?;
        }
    }
    Ok(Exit::Ok)
}
