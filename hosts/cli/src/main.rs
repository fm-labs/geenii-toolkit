//! Capability-free component host. No processing crate is statically linked.
use anyhow::{anyhow, bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;
use std::{fs::{File, OpenOptions}, io::{self, Read, Write}, path::{Path, PathBuf}};
use toolkit_common::{TEXT_MAX_BYTES, IMAGE_MAX_BYTES, INSPECT_MAX_BYTES};
use wasmtime::{component::{Component, Linker}, Config, Engine, Store, StoreLimits, StoreLimitsBuilder};

mod text_bind { wasmtime::component::bindgen!({ path: "../../crates/text/wit", world: "text" }); }
mod inspect_bind { wasmtime::component::bindgen!({ path: "../../crates/inspect/wit", world: "inspect" }); }
mod image_bind { wasmtime::component::bindgen!({ path: "../../crates/image/wit", world: "image" }); }

const TEXT_VERSION: &str = "0.1.0";
const INSPECT_VERSION: &str = "0.1.0";
const IMAGE_VERSION: &str = "0.1.0";

#[derive(Parser)]
#[command(name = "toolkit", version, about = "Local-first WASM toolkit")]
struct Args {
    /// Root of the versioned component repository (default: ./dist/components).
    #[arg(long, global = true)]
    components: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Text { #[command(subcommand)] command: TextCommand },
    Inspect { #[command(subcommand)] command: InspectCommand },
    Image { #[command(subcommand)] command: ImageCommand },
}
#[derive(Subcommand)]
enum TextCommand {
    /// Analyze UTF-8 input ("-" reads stdin). JSON output.
    Analyze { input: PathBuf, #[arg(long, default_value_t = 10)] top: u32 },
    /// Unicode normalization; writes UTF-8 to stdout.
    Normalize { input: PathBuf, #[arg(long, value_enum, default_value = "nfc")] form: Form },
}
#[derive(Subcommand)]
enum InspectCommand {
    /// Signature, SHA-256, header bytes and metadata hints.
    File { input: PathBuf },
}
#[derive(Clone, Copy, ValueEnum)]
enum Form { Nfc, Nfkc }
#[derive(Clone, Copy, ValueEnum)]
enum Format { Png, Jpeg, Webp }
impl From<Format> for image_bind::exports::api::Format {
    fn from(f: Format) -> Self {
        match f { Format::Png => Self::Png, Format::Jpeg => Self::Jpeg, Format::Webp => Self::Webp }
    }
}
#[derive(Subcommand)]
enum ImageCommand {
    /// Identify format and dimensions; does not fully validate pixels.
    Info { input: PathBuf },
    /// Convert still images. Output must not exist, or "-" for stdout.
    Convert {
        input: PathBuf, #[arg(short, long)] output: PathBuf,
        #[arg(long, value_enum)] format: Format,
        #[arg(long, default_value_t = 85)] quality: u8,
    },
    /// Resize to exact dimensions (may change aspect ratio).
    Resize {
        input: PathBuf, #[arg(short, long)] output: PathBuf,
        #[arg(long)] width: u32, #[arg(long)] height: u32,
        #[arg(long, value_enum)] format: Format,
        #[arg(long, default_value_t = 85)] quality: u8,
    },
}
fn read_input(path: &Path, max: usize) -> Result<Vec<u8>> {
    let reader: Box<dyn Read> = if path == Path::new("-") {
        Box::new(io::stdin())
    } else {
        Box::new(File::open(path).with_context(|| format!("Opening {}", path.display()))?)
    };
    let mut buffer = Vec::new();
    reader.take(max as u64 + 1).read_to_end(&mut buffer)?;
    if buffer.len() > max { bail!("Input exceeds {max} bytes"); }
    Ok(buffer)
}
fn read_text(path: &Path) -> Result<String> {
    String::from_utf8(read_input(path, TEXT_MAX_BYTES)?).context("Input must be valid UTF-8")
}
fn write_output(path: &Path, bytes: &[u8]) -> Result<()> {
    if path == Path::new("-") {
        io::stdout().lock().write_all(bytes)?;
    } else {
        let mut f = OpenOptions::new().write(true).create_new(true).open(path)
            .with_context(|| format!("Creating {} (will not overwrite)", path.display()))?;
        if let Err(e) = f.write_all(bytes) {
            drop(f);
            let _ = std::fs::remove_file(path);
            return Err(e.into());
        }
    }
    Ok(())
}
fn print_json(value: serde_json::Value) -> Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer_pretty(&mut stdout, &value)?;
    writeln!(stdout)?;
    Ok(())
}
struct State { limits: StoreLimits }
fn load(root: &Path, module: &str, version: &str) -> Result<(Component, Linker<State>, Store<State>)> {
    let mut cfg = Config::new();
    cfg.wasm_component_model(true).consume_fuel(true);
    let engine = Engine::new(&cfg).map_err(|e| anyhow!("{e:#}"))?;
    let path = root.join(module).join(version).join(format!("{module}.wasm"));
    let component = Component::from_file(&engine, &path)
        .map_err(|e| anyhow!("Loading {}: {e:#}; build it with npm run build -- {module}", path.display()))?;
    // No WASI linker: components cannot access filesystem, network or environment.
    let linker = Linker::new(&engine);
    let limits = StoreLimitsBuilder::new()
        .memory_size(512 * 1024 * 1024)
        .instances(32).memories(32).build();
    let mut store = Store::new(&engine, State { limits });
    store.limiter(|s| &mut s.limits);
    store.set_fuel(50_000_000_000).map_err(|e| anyhow!("{e:#}"))?;
    Ok((component, linker, store))
}
fn run(args: Args) -> Result<()> {
    let root = args.components.or_else(|| std::env::var_os("TOOLKIT_COMPONENT_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("dist/components"));
    match args.command {
        Command::Text { command } => {
            let (c, l, mut s) = load(&root, "text", TEXT_VERSION)?;
            let b = text_bind::Text::instantiate(&mut s, &c, &l).map_err(|e| anyhow!("{e:#}"))?;
            match command {
                TextCommand::Analyze { input, top } => {
                    let a = b.api().call_analyze(&mut s, &read_text(&input)?, top)
                        .map_err(|e| anyhow!("{e:#}"))?.map_err(|e| anyhow!("{e}"))?;
                    print_json(json!({
                        "bytes": a.bytes, "scalars": a.scalars, "graphemes": a.graphemes,
                        "words": a.words, "lines": a.lines, "uniqueWords": a.unique_words,
                        "topWords": a.top_words.iter().map(|w| json!({"word":w.word, "count":w.count})).collect::<Vec<_>>(),
                    }))?;
                }
                TextCommand::Normalize { input, form } => {
                    let form = match form {
                        Form::Nfc => text_bind::exports::api::Normalization::Nfc,
                        Form::Nfkc => text_bind::exports::api::Normalization::Nfkc,
                    };
                    let output = b.api().call_normalize(&mut s, &read_text(&input)?, form)
                        .map_err(|e| anyhow!("{e:#}"))?.map_err(|e| anyhow!("{e}"))?;
                    io::stdout().lock().write_all(output.as_bytes())?;
                }
            }
        }
        Command::Inspect { command: InspectCommand::File { input } } => {
            let (c, l, mut s) = load(&root, "inspect", INSPECT_VERSION)?;
            let b = inspect_bind::Inspect::instantiate(&mut s, &c, &l).map_err(|e| anyhow!("{e:#}"))?;
            let i = b.api().call_file(&mut s, &read_input(&input, INSPECT_MAX_BYTES)?)
                .map_err(|e| anyhow!("{e:#}"))?.map_err(|e| anyhow!("{e}"))?;
            print_json(json!({
                "bytes": i.bytes, "kind": i.kind, "mime": i.mime, "detection": i.detection,
                "sha256": i.sha256, "headerHex": i.header_hex, "validUtf8": i.valid_utf8,
                "details": i.details.iter().map(|d| json!({"name":d.name,"value":d.value})).collect::<Vec<_>>(),
            }))?;
        }
        Command::Image { command } => {
            let (c, l, mut s) = load(&root, "image", IMAGE_VERSION)?;
            let b = image_bind::Image::instantiate(&mut s, &c, &l).map_err(|e| anyhow!("{e:#}"))?;
            match command {
                ImageCommand::Info { input } => {
                    let i = b.api().call_probe(&mut s, &read_input(&input, IMAGE_MAX_BYTES)?)
                        .map_err(|e| anyhow!("{e:#}"))?.map_err(|e| anyhow!("{e}"))?;
                    let f = match i.format { image_bind::exports::api::Format::Png => "png",
                        image_bind::exports::api::Format::Jpeg => "jpeg", image_bind::exports::api::Format::Webp => "webp" };
                    print_json(json!({"width":i.width,"height":i.height,"format":f}))?;
                }
                ImageCommand::Convert { input, output, format, quality } => {
                    let result = b.api().call_convert(&mut s, &read_input(&input, IMAGE_MAX_BYTES)?, format.into(), quality)
                        .map_err(|e| anyhow!("{e:#}"))?.map_err(|e| anyhow!("{e}"))?;
                    write_output(&output, &result)?;
                }
                ImageCommand::Resize { input, output, width, height, format, quality } => {
                    let result = b.api().call_resize(&mut s, &read_input(&input, IMAGE_MAX_BYTES)?, width, height, format.into(), quality)
                        .map_err(|e| anyhow!("{e:#}"))?.map_err(|e| anyhow!("{e}"))?;
                    write_output(&output, &result)?;
                }
            }
        }
    }
    Ok(())
}
fn main() {
    if let Err(e) = run(Args::parse()) {
        eprintln!("toolkit: {e:#}");
        std::process::exit(1);
    }
}
