use super::prelude::*;
use toolkit_common::HASH_MAX_BYTES;

pub const VERSION: &str = "0.1.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/hash/wit", world: "hash" });
}
use bind::exports::api;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Algorithm {
    Sha256,
    Sha512,
    Blake3,
}
impl From<Algorithm> for api::Algorithm {
    fn from(a: Algorithm) -> Self {
        match a {
            Algorithm::Sha256 => Self::Sha256,
            Algorithm::Sha512 => Self::Sha512,
            Algorithm::Blake3 => Self::Blake3,
        }
    }
}
fn name(a: api::Algorithm) -> &'static str {
    match a {
        api::Algorithm::Sha256 => "sha256",
        api::Algorithm::Sha512 => "sha512",
        api::Algorithm::Blake3 => "blake3",
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub enum OutputFormat {
    /// {"bytes": n, "digests": [{"algorithm", "hex"}]}
    Json,
    /// "<hex>  <path>" per algorithm (sha256sum-style)
    Text,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Digest a file ("-" reads stdin). Repeat --algorithm for several digests in one pass.
    Digest {
        input: PathBuf,
        #[arg(short, long = "algorithm", value_enum, default_value = "sha256")]
        algorithms: Vec<Algorithm>,
        #[arg(long, value_enum, default_value = "json")]
        format: OutputFormat,
    },
    /// Compare a file with an expected hex digest. Exit 0 on match, 1 on mismatch.
    Verify {
        input: PathBuf,
        #[arg(short, long, value_enum)]
        algorithm: Algorithm,
        /// Expected digest: hex digits only (either case), exact length.
        #[arg(long)]
        expected: String,
    },
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "hash", VERSION)?;
    let b = bind::Hash::instantiate(&mut s, &c, &l).map_err(packaging)?;
    match cmd {
        Cmd::Digest {
            input,
            algorithms,
            format,
        } => {
            let data = read_input(&input, HASH_MAX_BYTES)?;
            let algorithms: Vec<api::Algorithm> = algorithms.into_iter().map(Into::into).collect();
            let digests = b
                .api()
                .call_digest_many(&mut s, &data, &algorithms)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            match format {
                OutputFormat::Json => print_json(json!({
                    "bytes": data.len(),
                    "digests": digests.iter().map(|d| json!({"algorithm": name(d.algorithm), "hex": d.hex})).collect::<Vec<_>>(),
                }))?,
                OutputFormat::Text => {
                    let label = input.display().to_string();
                    let lines: String = digests
                        .iter()
                        .map(|d| format!("{}  {label}\n", d.hex))
                        .collect();
                    print_text(&lines)?;
                }
            }
            Ok(Exit::Ok)
        }
        Cmd::Verify {
            input,
            algorithm,
            expected,
        } => {
            let data = read_input(&input, HASH_MAX_BYTES)?;
            let v = b
                .api()
                .call_verify(&mut s, &data, algorithm.into(), &expected)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            print_json(json!({
                "algorithm": name(v.algorithm), "matches": v.matches,
                "expectedHex": v.expected_hex, "actualHex": v.actual_hex,
            }))?;
            Ok(if v.matches { Exit::Ok } else { Exit::Negative })
        }
    }
}
