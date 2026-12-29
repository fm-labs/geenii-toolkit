//! Capability-free component host. No processing crate is statically linked: every
//! operation runs inside its versioned WASM component (see host.rs for limits).
mod host;
mod modules;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "toolkit",
    version,
    about = "Local-first WASM toolkit",
    after_help = "Exit codes: 0 ok, 1 negative result (digest mismatch, texts differ, no regex match), 2 usage, 3 file I/O, \
4 input rejected, 5 component missing/mismatched, 6 component failure. See docs/API.md."
)]
struct Args {
    /// Root of the versioned component repository (default: $TOOLKIT_COMPONENT_DIR or ./dist/components).
    #[arg(long, global = true)]
    components: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Unicode text analysis and normalization.
    Text {
        #[command(subcommand)]
        command: modules::text::Cmd,
    },
    /// File type, SHA-256 and header inspection.
    Inspect {
        #[command(subcommand)]
        command: modules::inspect::Cmd,
    },
    /// PNG/JPEG/WebP info, conversion and resizing.
    Image {
        #[command(subcommand)]
        command: modules::image::Cmd,
    },
    /// SHA-256, SHA-512 and BLAKE3 digests and verification.
    Hash {
        #[command(subcommand)]
        command: modules::hash::Cmd,
    },
    /// Analyze Markdown or render it to safe HTML.
    Markdown {
        #[command(subcommand)]
        command: modules::markdown::Cmd,
    },
    /// Regular-expression search and replace (linear-time engine).
    Regex {
        #[command(subcommand)]
        command: modules::regex::Cmd,
    },
    /// Decode, encode and transcode character encodings (WHATWG labels).
    Encoding {
        #[command(subcommand)]
        command: modules::encoding::Cmd,
    },
    /// Compare two texts: change runs or a unified diff.
    Diff {
        #[command(subcommand)]
        command: modules::diff::Cmd,
    },
    /// Base64 (standard/URL-safe) encoding and data: URLs.
    Base64 {
        #[command(subcommand)]
        command: modules::base64::Cmd,
    },
    /// CSV/TSV inspection, preview, JSON export and re-delimiting.
    Csv {
        #[command(subcommand)]
        command: modules::csv::Cmd,
    },
    /// QR code generation: SVG, PNG, terminal output and symbol info.
    Qr {
        #[command(subcommand)]
        command: modules::qr::Cmd,
    },
    /// PDF page count, splitting into page ranges, merging, password protection and removal.
    Pdf {
        #[command(subcommand)]
        command: modules::pdf::Cmd,
    },
}

fn run(args: Args) -> anyhow::Result<host::Exit> {
    let root = args
        .components
        .or_else(|| std::env::var_os("TOOLKIT_COMPONENT_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("dist/components"));
    match args.command {
        Command::Text { command } => modules::text::run(&root, command),
        Command::Inspect { command } => modules::inspect::run(&root, command),
        Command::Image { command } => modules::image::run(&root, command),
        Command::Hash { command } => modules::hash::run(&root, command),
        Command::Diff { command } => modules::diff::run(&root, command),
        Command::Encoding { command } => modules::encoding::run(&root, command),
        Command::Regex { command } => modules::regex::run(&root, command),
        Command::Markdown { command } => modules::markdown::run(&root, command),
        Command::Base64 { command } => modules::base64::run(&root, command),
        Command::Csv { command } => modules::csv::run(&root, command),
        Command::Qr { command } => modules::qr::run(&root, command),
        Command::Pdf { command } => modules::pdf::run(&root, command),
    }
}

fn main() {
    // clap prints usage errors itself and exits with status 2.
    match run(Args::parse()) {
        Ok(exit) => std::process::exit(exit as i32),
        Err(e) => {
            eprintln!("toolkit: {e:#}");
            std::process::exit(host::exit_code(&e));
        }
    }
}
