use super::prelude::*;
use crate::host::fail;
use std::collections::HashSet;
use toolkit_common::PDF_MAX_INPUT;

pub const VERSION: &str = "0.1.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/pdf/wit", world: "pdf" });
}
use bind::exports::api;

#[derive(Subcommand)]
pub enum Cmd {
    /// Print the number of pages.
    PageCount { input: PathBuf },
    /// Split a PDF into several PDFs, one per page range (default: one per page).
    ///
    /// Writes <prefix>-<first>.pdf or <prefix>-<first>-<last>.pdf into the output directory
    /// (never overwriting) and prints each path. Bookmarks are not copied.
    Split {
        input: PathBuf,
        /// Comma-separated pages or ranges, one output file each: "1-3,5,8-" ("8-": to the end).
        #[arg(short, long, conflicts_with = "every")]
        pages: Option<String>,
        /// Put N consecutive pages in each output file.
        #[arg(long, value_name = "N")]
        every: Option<u32>,
        /// Directory for the output files (must exist).
        #[arg(short = 'd', long, default_value = ".")]
        output_dir: PathBuf,
        /// File name prefix (default: the input file name without ".pdf", or "page" for stdin).
        #[arg(long)]
        prefix: Option<String>,
    },
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "pdf", VERSION)?;
    let b = bind::Pdf::instantiate(&mut s, &c, &l).map_err(packaging)?;
    let api = b.api();
    match cmd {
        Cmd::PageCount { input } => {
            let n = api
                .call_page_count(&mut s, &read_input(&input, PDF_MAX_INPUT)?)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            print_text(&format!("{n}\n"))?;
        }
        Cmd::Split {
            input,
            pages,
            every,
            output_dir,
            prefix,
        } => {
            let prefix = match prefix {
                Some(p) => p,
                None if input == Path::new("-") => "page".into(),
                None => input
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "page".into()),
            };
            if prefix.is_empty() || prefix.contains(['/', '\\']) || prefix == "." || prefix == ".."
            {
                return Err(fail(
                    Exit::Rejected,
                    "--prefix must be a non-empty file name without path separators",
                ));
            }
            let bytes = read_input(&input, PDF_MAX_INPUT)?;
            let parts = match every {
                Some(n) => api.call_split_every(&mut s, &bytes, n),
                None => api.call_split(&mut s, &bytes, pages.as_deref().unwrap_or("")),
            }
            .map_err(trap)?
            .map_err(|e| crate::guest_err!(api, e))?;
            // Check every destination before writing anything.
            let mut names = HashSet::new();
            let mut paths = Vec::with_capacity(parts.len());
            for p in &parts {
                let name = if p.first_page == p.last_page {
                    format!("{prefix}-{}.pdf", p.first_page)
                } else {
                    format!("{prefix}-{}-{}.pdf", p.first_page, p.last_page)
                };
                if !names.insert(name.clone()) {
                    return Err(fail(
                        Exit::Rejected,
                        format!("Two parts would both be named {name}; list each range once"),
                    ));
                }
                let path = output_dir.join(name);
                if path.exists() {
                    return Err(fail(
                        Exit::Io,
                        format!("{} already exists (will not overwrite)", path.display()),
                    ));
                }
                paths.push(path);
            }
            for (p, path) in parts.iter().zip(&paths) {
                write_output(path, &p.bytes)?;
                print_text(&format!("{}\n", path.display()))?;
            }
        }
    }
    Ok(Exit::Ok)
}
