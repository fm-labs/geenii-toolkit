use super::prelude::*;
use toolkit_common::{DIFF_DEFAULT_RUNS, DIFF_MAX_BYTES};

pub const VERSION: &str = "0.1.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/diff/wit", world: "diff" });
}
use bind::exports::api;

#[derive(Clone, Copy, ValueEnum)]
pub enum Granularity {
    Line,
    Word,
}
#[derive(Clone, Copy, ValueEnum)]
pub enum Algorithm {
    Myers,
    Patience,
    Histogram,
}
impl From<Algorithm> for api::Algorithm {
    fn from(a: Algorithm) -> Self {
        match a {
            Algorithm::Myers => Self::Myers,
            Algorithm::Patience => Self::Patience,
            Algorithm::Histogram => Self::Histogram,
        }
    }
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Equal/insert/delete runs as JSON (UTF-8 byte offsets). Exit 0 if identical, 1 if different.
    Compare {
        old: PathBuf,
        new: PathBuf,
        #[arg(long, value_enum, default_value = "line")]
        granularity: Granularity,
        #[arg(long, value_enum, default_value = "myers")]
        algorithm: Algorithm,
        /// Treat CRLF and LF line ends as equal.
        #[arg(long)]
        ignore_cr: bool,
        /// Runs to list (1..10000); stats always cover the whole diff.
        #[arg(long, default_value_t = DIFF_DEFAULT_RUNS)]
        max_runs: u32,
    },
    /// Unified diff to stdout ("" if identical). Exit 0 if identical, 1 if different.
    Unified {
        old: PathBuf,
        new: PathBuf,
        /// Unchanged lines around each change (0..100).
        #[arg(short = 'U', long, default_value_t = 3)]
        context: u32,
        #[arg(long, value_enum, default_value = "myers")]
        algorithm: Algorithm,
        #[arg(long)]
        ignore_cr: bool,
        /// Header labels (default: the paths as given).
        #[arg(long)]
        old_label: Option<String>,
        #[arg(long)]
        new_label: Option<String>,
    },
}

fn read_pair(old: &Path, new: &Path) -> Result<(String, String)> {
    if old == Path::new("-") && new == Path::new("-") {
        return Err(crate::host::fail(
            Exit::Rejected,
            "Only one of the two inputs can be stdin",
        ));
    }
    let a = read_text(old, DIFF_MAX_BYTES)?;
    let b = read_text(new, DIFF_MAX_BYTES - a.len())?;
    Ok((a, b))
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "diff", VERSION)?;
    let b = bind::Diff::instantiate(&mut s, &c, &l).map_err(packaging)?;
    match cmd {
        Cmd::Compare {
            old,
            new,
            granularity,
            algorithm,
            ignore_cr,
            max_runs,
        } => {
            let (a, n) = read_pair(&old, &new)?;
            let options = api::CompareOptions {
                granularity: match granularity {
                    Granularity::Line => api::Granularity::Line,
                    Granularity::Word => api::Granularity::Word,
                },
                algorithm: algorithm.into(),
                ignore_cr,
                max_runs,
            };
            let r = b
                .api()
                .call_compare(&mut s, &a, &n, options)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            print_json(json!({
                "identical": r.identical, "oldTokens": r.old_tokens, "newTokens": r.new_tokens,
                "stats": {"equal": r.stats.equal, "inserted": r.stats.inserted, "deleted": r.stats.deleted},
                "truncated": r.truncated,
                "runs": r.runs.iter().map(|x| json!({
                    "kind": match x.kind { api::ChangeKind::Equal => "equal", api::ChangeKind::Insert => "insert", api::ChangeKind::Delete => "delete" },
                    "oldStart": x.old_start, "oldEnd": x.old_end, "newStart": x.new_start, "newEnd": x.new_end,
                    "oldToken": x.old_token, "newToken": x.new_token, "tokens": x.tokens,
                })).collect::<Vec<_>>(),
            }))?;
            Ok(if r.identical {
                Exit::Ok
            } else {
                Exit::Negative
            })
        }
        Cmd::Unified {
            old,
            new,
            context,
            algorithm,
            ignore_cr,
            old_label,
            new_label,
        } => {
            let (a, n) = read_pair(&old, &new)?;
            let options = api::UnifiedOptions {
                algorithm: algorithm.into(),
                ignore_cr,
                context,
                old_label: old_label.unwrap_or_else(|| old.display().to_string()),
                new_label: new_label.unwrap_or_else(|| new.display().to_string()),
            };
            let patch = b
                .api()
                .call_unified(&mut s, &a, &n, &options)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            print_text(&patch)?;
            Ok(if patch.is_empty() {
                Exit::Ok
            } else {
                Exit::Negative
            })
        }
    }
}
