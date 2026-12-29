//! Host helpers shared by every module command: component loading with limits,
//! capped input, create-new output, JSON output and the exit-code policy.
use anyhow::{anyhow, Result};
use std::{
    fmt,
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};
use wasmtime::{
    component::{Component, Linker},
    Config, Engine, Store, StoreLimits, StoreLimitsBuilder,
};

/// Exit status of the `toolkit` binary (documented in docs/API.md, "CLI exit codes").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// Success.
    Ok = 0,
    /// The operation ran but its answer is negative (e.g. `hash verify` mismatch).
    Negative = 1,
    /// Invalid command line (clap's own status).
    #[allow(dead_code)]
    Usage = 2,
    /// File input/output failed: missing or unreadable input, existing output, write error.
    Io = 3,
    /// The input was rejected: over a size limit, not UTF-8 where text is required,
    /// or the component returned a declared error (malformed data, invalid option, ...).
    Rejected = 4,
    /// The component is missing, invalid, or does not match this CLI (packaging problem).
    Packaging = 5,
    /// The component trapped, exhausted its fuel/memory budget, or another internal error.
    Runtime = 6,
}

/// An error carrying the exit status it should produce.
#[derive(Debug)]
pub struct Failure {
    pub exit: Exit,
    pub message: String,
}
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Failure {}

pub fn fail(exit: Exit, message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Failure {
        exit,
        message: message.into(),
    })
}
/// Exit status for an error chain; anything unclassified is an internal error.
pub fn exit_code(e: &anyhow::Error) -> i32 {
    e.chain()
        .find_map(|c| c.downcast_ref::<Failure>())
        .map_or(Exit::Runtime as i32, |f| f.exit as i32)
}
/// A wasmtime error while calling an export: trap, fuel or memory exhaustion.
pub fn trap(e: wasmtime::Error) -> anyhow::Error {
    fail(Exit::Runtime, format!("Component failed: {e:#}"))
}
/// Instantiation failure: the component does not match the WIT this CLI was built with.
pub fn packaging(e: wasmtime::Error) -> anyhow::Error {
    fail(
        Exit::Packaging,
        format!("Component does not match this CLI: {e:#}"),
    )
}
/// A structured guest error: `code: message (at offset)`.
pub fn guest_error(code: &str, message: &str, offset: Option<u32>) -> anyhow::Error {
    let at = offset.map(|o| format!(" (at {o})")).unwrap_or_default();
    fail(Exit::Rejected, format!("{code}: {message}{at}"))
}

/// Converts a module's WIT `toolkit-error` into an exit-4 error. The `error-code`
/// enum is declared identically in every M1+ world, so the cases line up.
#[macro_export]
macro_rules! guest_err {
    ($($api:ident)::+, $e:expr) => {{
        use $($api)::+::ErrorCode as C;
        let e = $e;
        let code = match e.code {
            C::InvalidInput => "invalid-input",
            C::UnsupportedFormat => "unsupported-format",
            C::UnsupportedOperation => "unsupported-operation",
            C::LimitExceeded => "limit-exceeded",
            C::MalformedData => "malformed-data",
            C::IntegrityError => "integrity-error",
            C::Encrypted => "encrypted",
            C::NotFound => "not-found",
            C::InternalError => "internal-error",
        };
        $crate::host::guest_error(code, &e.message, e.offset)
    }};
}

/// Read a file (or stdin for "-"), refusing more than `max` bytes.
pub fn read_input(path: &Path, max: usize) -> Result<Vec<u8>> {
    let reader: Box<dyn Read> = if path == Path::new("-") {
        Box::new(io::stdin())
    } else {
        Box::new(
            File::open(path)
                .map_err(|e| fail(Exit::Io, format!("Opening {}: {e}", path.display())))?,
        )
    };
    let mut buffer = Vec::new();
    reader
        .take(max as u64 + 1)
        .read_to_end(&mut buffer)
        .map_err(|e| fail(Exit::Io, format!("Reading {}: {e}", path.display())))?;
    if buffer.len() > max {
        return Err(fail(
            Exit::Rejected,
            format!("{}: input exceeds {max} bytes", path.display()),
        ));
    }
    Ok(buffer)
}
/// Read UTF-8 text, refusing more than `max` bytes.
pub fn read_text(path: &Path, max: usize) -> Result<String> {
    String::from_utf8(read_input(path, max)?).map_err(|e| {
        fail(
            Exit::Rejected,
            format!(
                "{}: input must be valid UTF-8 (invalid byte at {})",
                path.display(),
                e.utf8_error().valid_up_to()
            ),
        )
    })
}
/// Write to a new file (never overwrites; removes a partial file on error) or stdout for "-".
pub fn write_output(path: &Path, bytes: &[u8]) -> Result<()> {
    if path == Path::new("-") {
        io::stdout()
            .lock()
            .write_all(bytes)
            .map_err(|e| fail(Exit::Io, format!("Writing stdout: {e}")))?;
    } else {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| {
                fail(
                    Exit::Io,
                    format!("Creating {} (will not overwrite): {e}", path.display()),
                )
            })?;
        if let Err(e) = f.write_all(bytes) {
            drop(f);
            let _ = std::fs::remove_file(path);
            return Err(fail(Exit::Io, format!("Writing {}: {e}", path.display())));
        }
    }
    Ok(())
}
pub fn print_json(value: serde_json::Value) -> Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer_pretty(&mut stdout, &value)?;
    writeln!(stdout)?;
    Ok(())
}
pub fn print_text(text: &str) -> Result<()> {
    io::stdout()
        .lock()
        .write_all(text.as_bytes())
        .map_err(|e| fail(Exit::Io, format!("Writing stdout: {e}")))
}

pub struct State {
    limits: StoreLimits,
}
pub type Loaded = (Component, Linker<State>, Store<State>);

/// Per-call execution budget for every component.
const MEMORY_LIMIT: usize = 512 * 1024 * 1024;
const FUEL: u64 = 50_000_000_000;

/// Load `<root>/<module>/<version>/<module>.wasm` with an empty linker (no WASI:
/// no filesystem, network, clock or environment), a memory cap and a fuel budget.
pub fn load(root: &Path, module: &str, version: &str) -> Result<Loaded> {
    let mut cfg = Config::new();
    cfg.wasm_component_model(true).consume_fuel(true);
    let engine = Engine::new(&cfg).map_err(|e| anyhow!("{e:#}"))?;
    let path = root
        .join(module)
        .join(version)
        .join(format!("{module}.wasm"));
    let component = Component::from_file(&engine, &path).map_err(|e| {
        fail(
            Exit::Packaging,
            format!(
                "Loading {}: {e:#}; build it with pnpm run build {module}",
                path.display()
            ),
        )
    })?;
    let linker = Linker::new(&engine);
    let limits = StoreLimitsBuilder::new()
        .memory_size(MEMORY_LIMIT)
        .instances(32)
        .memories(32)
        .build();
    let mut store = Store::new(&engine, State { limits });
    store.limiter(|s| &mut s.limits);
    store.set_fuel(FUEL).map_err(|e| anyhow!("{e:#}"))?;
    Ok((component, linker, store))
}
