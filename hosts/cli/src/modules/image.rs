use super::prelude::*;
use toolkit_common::IMAGE_MAX_BYTES;

pub const VERSION: &str = "0.2.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/image/wit", world: "image" });
}
use bind::exports::api;

#[derive(Clone, Copy, ValueEnum)]
pub enum Format {
    Png,
    Jpeg,
    Webp,
}
impl From<Format> for api::Format {
    fn from(f: Format) -> Self {
        match f {
            Format::Png => Self::Png,
            Format::Jpeg => Self::Jpeg,
            Format::Webp => Self::Webp,
        }
    }
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Identify format and dimensions; does not fully validate pixels.
    Info { input: PathBuf },
    /// Convert still images. Output must not exist, or "-" for stdout.
    Convert {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, value_enum)]
        format: Format,
        #[arg(long, default_value_t = 85)]
        quality: u8,
    },
    /// Resize to exact dimensions (may change aspect ratio).
    Resize {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long)]
        width: u32,
        #[arg(long)]
        height: u32,
        #[arg(long, value_enum)]
        format: Format,
        #[arg(long, default_value_t = 85)]
        quality: u8,
    },
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "image", VERSION)?;
    let b = bind::Image::instantiate(&mut s, &c, &l).map_err(packaging)?;
    match cmd {
        Cmd::Info { input } => {
            let i = b
                .api()
                .call_probe(&mut s, &read_input(&input, IMAGE_MAX_BYTES)?)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            let f = match i.format {
                api::Format::Png => "png",
                api::Format::Jpeg => "jpeg",
                api::Format::Webp => "webp",
            };
            print_json(json!({"width": i.width, "height": i.height, "format": f}))?;
        }
        Cmd::Convert {
            input,
            output,
            format,
            quality,
        } => {
            let result = b
                .api()
                .call_convert(
                    &mut s,
                    &read_input(&input, IMAGE_MAX_BYTES)?,
                    format.into(),
                    quality,
                )
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, &result)?;
        }
        Cmd::Resize {
            input,
            output,
            width,
            height,
            format,
            quality,
        } => {
            let result = b
                .api()
                .call_resize(
                    &mut s,
                    &read_input(&input, IMAGE_MAX_BYTES)?,
                    width,
                    height,
                    format.into(),
                    quality,
                )
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, &result)?;
        }
    }
    Ok(Exit::Ok)
}
