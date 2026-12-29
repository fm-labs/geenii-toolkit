use super::prelude::*;
use crate::host::fail;
use std::collections::HashSet;
use toolkit_common::{PDF_MAX_INPUT, PDF_MAX_MERGE_FILES, PDF_MAX_MERGE_INPUT};

pub const VERSION: &str = "0.4.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/pdf/wit", world: "pdf" });
}
use bind::exports::api;

#[derive(Clone, Copy, ValueEnum)]
pub enum Cipher {
    /// AES-256 (PDF 2.0 / 1.7 extension level 8). Recommended.
    Aes256,
    /// AES-128 (PDF 1.6), for older readers; passwords limited to 32 Latin-1 characters.
    Aes128,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Permission {
    Print,
    PrintHighQuality,
    Modify,
    Copy,
    Annotate,
    FillForms,
    Accessibility,
    Assemble,
}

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
    /// Merge PDFs into one, in the order given.
    ///
    /// Takes every page of each input unless --pages selects some. Bookmarks, named
    /// destinations and form dictionaries are not copied.
    Merge {
        /// Input PDFs in order ("-" reads stdin, at most once).
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Pages to take from input N (1-based), e.g. "2=1-3,5" or "1=4,1-3"; repeatable.
        #[arg(short, long, value_name = "N=RANGES")]
        pages: Vec<String>,
        /// Output file (never overwritten; "-" writes stdout).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Password-protect a PDF (AES-256 by default).
    ///
    /// Passwords given as options are visible to other local users (process list, shell
    /// history); prefer the environment variables. At least one password is required; without
    /// an owner password the user password is also the owner password, and without a user
    /// password the file opens without one but keeps the restrictions of --deny.
    Encrypt {
        /// Input PDF ("-" reads stdin).
        input: PathBuf,
        /// Output file (never overwritten; "-" writes stdout).
        #[arg(short, long)]
        output: PathBuf,
        /// Password needed to open the document.
        #[arg(long, env = "TOOLKIT_PDF_USER_PASSWORD", hide_env_values = true)]
        user_password: Option<String>,
        /// Password that grants every permission.
        #[arg(long, env = "TOOLKIT_PDF_OWNER_PASSWORD", hide_env_values = true)]
        owner_password: Option<String>,
        #[arg(long, value_enum, default_value_t = Cipher::Aes256)]
        cipher: Cipher,
        /// Permissions to withhold from user-password readers (comma-separated); readers
        /// enforce these, the owner password lifts them.
        #[arg(long, value_enum, value_delimiter = ',')]
        deny: Vec<Permission>,
    },
    /// Remove password protection and permission restrictions from a PDF.
    ///
    /// Either the user or the owner password opens the file; none is needed when its user
    /// password is empty. Prints how the file was protected to stderr. A password given as an
    /// option is visible to other local users; prefer TOOLKIT_PDF_PASSWORD.
    Decrypt {
        /// Encrypted PDF ("-" reads stdin).
        input: PathBuf,
        /// Output file (never overwritten; "-" writes stdout).
        #[arg(short, long)]
        output: PathBuf,
        /// User or owner password (empty: the file opens without one).
        #[arg(long, env = "TOOLKIT_PDF_PASSWORD", hide_env_values = true)]
        password: Option<String>,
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
        Cmd::Merge {
            inputs,
            pages,
            output,
        } => {
            if inputs.len() > PDF_MAX_MERGE_FILES {
                return Err(fail(
                    Exit::Rejected,
                    format!(
                        "{} files to merge; maximum is {PDF_MAX_MERGE_FILES}",
                        inputs.len()
                    ),
                ));
            }
            if inputs.iter().filter(|p| *p == Path::new("-")).count() > 1 {
                return Err(fail(Exit::Rejected, "stdin (\"-\") can be read only once"));
            }
            let selections = merge_pages(&pages, inputs.len())?;
            if output != Path::new("-") && output.exists() {
                return Err(fail(
                    Exit::Io,
                    format!("{} already exists (will not overwrite)", output.display()),
                ));
            }
            let mut docs = Vec::with_capacity(inputs.len());
            let mut total = 0usize;
            for (path, pages) in inputs.iter().zip(selections) {
                let bytes = read_input(path, PDF_MAX_INPUT)?;
                total += bytes.len();
                if total > PDF_MAX_MERGE_INPUT {
                    return Err(fail(
                        Exit::Rejected,
                        format!("The files to merge total more than {PDF_MAX_MERGE_INPUT} bytes"),
                    ));
                }
                docs.push(api::MergeInput { bytes, pages });
            }
            let merged = api
                .call_merge(&mut s, &docs)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, &merged)?;
        }
        Cmd::Encrypt {
            input,
            output,
            user_password,
            owner_password,
            cipher,
            deny,
        } => {
            let user_password = user_password.unwrap_or_default();
            let owner_password = owner_password.unwrap_or_default();
            if user_password.is_empty() && owner_password.is_empty() {
                return Err(fail(
                    Exit::Rejected,
                    "Set --user-password, --owner-password or both (or TOOLKIT_PDF_USER_PASSWORD / TOOLKIT_PDF_OWNER_PASSWORD)",
                ));
            }
            if output != Path::new("-") && output.exists() {
                return Err(fail(
                    Exit::Io,
                    format!("{} already exists (will not overwrite)", output.display()),
                ));
            }
            let allow = |p| !deny.contains(&p);
            let options = api::EncryptOptions {
                user_password,
                owner_password,
                cipher: match cipher {
                    Cipher::Aes256 => api::Cipher::Aes256,
                    Cipher::Aes128 => api::Cipher::Aes128,
                },
                permissions: api::Permissions {
                    print: allow(Permission::Print),
                    print_high_quality: allow(Permission::PrintHighQuality),
                    modify: allow(Permission::Modify),
                    copy: allow(Permission::Copy),
                    annotate: allow(Permission::Annotate),
                    fill_forms: allow(Permission::FillForms),
                    accessibility: allow(Permission::Accessibility),
                    assemble: allow(Permission::Assemble),
                },
            };
            let mut entropy = [0u8; 32];
            getrandom::fill(&mut entropy).map_err(|e| {
                fail(
                    Exit::Runtime,
                    format!("No operating-system randomness: {e}"),
                )
            })?;
            let bytes = read_input(&input, PDF_MAX_INPUT)?;
            let encrypted = api
                .call_encrypt(&mut s, &bytes, &options, &entropy)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, &encrypted)?;
        }
        Cmd::Decrypt {
            input,
            output,
            password,
        } => {
            if output != Path::new("-") && output.exists() {
                return Err(fail(
                    Exit::Io,
                    format!("{} already exists (will not overwrite)", output.display()),
                ));
            }
            let bytes = read_input(&input, PDF_MAX_INPUT)?;
            let d = api
                .call_decrypt(&mut s, &bytes, password.as_deref().unwrap_or(""))
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            let method = match d.method {
                api::Method::Aes256 => "AES-256".to_string(),
                api::Method::Aes128 => "AES-128".to_string(),
                api::Method::Rc4(bits) => format!("RC4 {bits}-bit"),
            };
            let opened = match d.opened_with {
                api::OpenedWith::NoPassword => "no password needed",
                api::OpenedWith::UserPassword => "opened with the user password",
                api::OpenedWith::OwnerPassword => "opened with the owner password",
            };
            let p = &d.permissions;
            let withheld: Vec<&str> = [
                (p.print, "print"),
                (p.print_high_quality, "print-high-quality"),
                (p.modify, "modify"),
                (p.copy, "copy"),
                (p.annotate, "annotate"),
                (p.fill_forms, "fill-forms"),
                (p.accessibility, "accessibility"),
                (p.assemble, "assemble"),
            ]
            .into_iter()
            .filter_map(|(allowed, name)| (!allowed).then_some(name))
            .collect();
            write_output(&output, &d.bytes)?;
            eprintln!(
                "Decrypted: {method}, {opened}; restrictions removed: {}",
                if withheld.is_empty() {
                    "none".to_string()
                } else {
                    withheld.join(", ")
                }
            );
        }
    }
    Ok(Exit::Ok)
}

/// Turns the `--pages N=RANGES` options into one range string per input ("" = every page).
fn merge_pages(options: &[String], inputs: usize) -> Result<Vec<String>> {
    let mut pages = vec![None; inputs];
    for option in options {
        let parsed = option.split_once('=').and_then(|(n, ranges)| {
            let n: usize = n.trim().parse().ok()?;
            (1..=inputs).contains(&n).then(|| (n, ranges.to_string()))
        });
        let Some((n, ranges)) = parsed else {
            return Err(fail(
                Exit::Rejected,
                format!(
                    "--pages {option:?}: expected N=RANGES with N from 1 to {inputs} (the input's position)"
                ),
            ));
        };
        if pages[n - 1].replace(ranges).is_some() {
            return Err(fail(
                Exit::Rejected,
                format!("--pages is given twice for input {n}"),
            ));
        }
    }
    Ok(pages.into_iter().map(Option::unwrap_or_default).collect())
}
