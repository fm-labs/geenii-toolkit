use super::prelude::*;
use toolkit_common::REGEX_MAX_INPUT;

pub const VERSION: &str = "0.1.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/regex/wit", world: "regex" });
}
use bind::exports::api;

#[derive(clap::Args)]
pub struct Pattern {
    /// Rust regex syntax (linear-time; no look-around or backreferences).
    #[arg(short, long)]
    pattern: String,
    /// Case-insensitive.
    #[arg(short = 'i', long)]
    ignore_case: bool,
    /// ^ and $ match at line boundaries.
    #[arg(short = 'm', long)]
    multi_line: bool,
    /// . also matches newline.
    #[arg(short = 's', long)]
    dot_all: bool,
}
impl Pattern {
    fn flags(&self) -> api::RegexFlags {
        api::RegexFlags {
            case_insensitive: self.ignore_case,
            multi_line: self.multi_line,
            dot_matches_new_line: self.dot_all,
        }
    }
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Matches as JSON (UTF-8 byte offsets). Exit 0 if anything matched, 1 if not.
    Find {
        input: PathBuf,
        #[command(flatten)]
        pattern: Pattern,
        /// Matches listed (1..10000); "total" still counts all.
        #[arg(long, default_value_t = 100)]
        max_matches: u32,
    },
    /// Replace matches; writes the text to -o (default stdout).
    Replace {
        input: PathBuf,
        #[command(flatten)]
        pattern: Pattern,
        /// Replacement; $1, ${name} and $$ expand unless --literal.
        #[arg(short, long)]
        replacement: String,
        /// Insert the replacement as is ("$" has no meaning).
        #[arg(long)]
        literal: bool,
        /// Replace at most N matches (0 = all).
        #[arg(long, default_value_t = 0)]
        max_replacements: u32,
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "regex", VERSION)?;
    let b = bind::Regex::instantiate(&mut s, &c, &l).map_err(packaging)?;
    match cmd {
        Cmd::Find {
            input,
            pattern,
            max_matches,
        } => {
            let text = read_text(&input, REGEX_MAX_INPUT)?;
            let r = b
                .api()
                .call_find(
                    &mut s,
                    &text,
                    &pattern.pattern,
                    pattern.flags(),
                    max_matches,
                )
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            print_json(json!({
                "total": r.total, "truncated": r.truncated, "groups": r.groups,
                "matches": r.matches.iter().map(|m| json!({
                    "start": m.start, "end": m.end, "text": m.text,
                    "captures": m.captures.iter().map(|c| json!({
                        "group": c.group, "name": c.name, "start": c.start, "end": c.end, "text": c.text,
                    })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            }))?;
            Ok(if r.total > 0 {
                Exit::Ok
            } else {
                Exit::Negative
            })
        }
        Cmd::Replace {
            input,
            pattern,
            replacement,
            literal,
            max_replacements,
            output,
        } => {
            let text = read_text(&input, REGEX_MAX_INPUT)?;
            let options = api::ReplaceOptions {
                mode: if literal {
                    api::ReplacementMode::Literal
                } else {
                    api::ReplacementMode::Expand
                },
                max_replacements,
            };
            let r = b
                .api()
                .call_replace(
                    &mut s,
                    &text,
                    &pattern.pattern,
                    pattern.flags(),
                    &replacement,
                    options,
                )
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            eprintln!("toolkit: {} replacement(s)", r.replacements);
            write_output(&output, r.text.as_bytes())?;
            Ok(Exit::Ok)
        }
    }
}
