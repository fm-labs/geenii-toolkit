use super::prelude::*;
use toolkit_common::INSPECT_MAX_BYTES;

pub const VERSION: &str = "0.2.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/inspect/wit", world: "inspect" });
}
use bind::exports::api;

#[derive(Subcommand)]
pub enum Cmd {
    /// Signature, SHA-256, header bytes and metadata hints.
    File { input: PathBuf },
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let Cmd::File { input } = cmd;
    let (c, l, mut s) = load(root, "inspect", VERSION)?;
    let b = bind::Inspect::instantiate(&mut s, &c, &l).map_err(packaging)?;
    let i = b
        .api()
        .call_file(&mut s, &read_input(&input, INSPECT_MAX_BYTES)?)
        .map_err(trap)?
        .map_err(|e| crate::guest_err!(api, e))?;
    print_json(json!({
        "bytes": i.bytes, "kind": i.kind, "mime": i.mime, "detection": i.detection,
        "sha256": i.sha256, "headerHex": i.header_hex, "validUtf8": i.valid_utf8,
        "details": i.details.iter().map(|d| json!({"name": d.name, "value": d.value})).collect::<Vec<_>>(),
    }))?;
    Ok(Exit::Ok)
}
