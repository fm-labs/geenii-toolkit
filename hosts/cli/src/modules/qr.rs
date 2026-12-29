use super::prelude::*;
use toolkit_common::QR_MAX_INPUT;

pub const VERSION: &str = "0.1.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/qr/wit", world: "qr" });
}
use bind::exports::api;

#[derive(Clone, Copy, ValueEnum)]
pub enum Ec {
    /// About 7 % of the symbol can be restored.
    Low,
    /// About 15 %.
    Medium,
    /// About 25 %.
    Quartile,
    /// About 30 %.
    High,
}

/// "#rgb", "#rrggbb", "#rrggbbaa" (the "#" is optional) or "transparent" → 0xRRGGBBAA.
fn color(s: &str) -> std::result::Result<u32, String> {
    if s.eq_ignore_ascii_case("transparent") {
        return Ok(0);
    }
    let hex = s.strip_prefix('#').unwrap_or(s);
    let bad = || format!("{s:?}: use #rgb, #rrggbb, #rrggbbaa or transparent");
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let full = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>() + "ff",
        6 => format!("{hex}ff"),
        8 => hex.to_string(),
        _ => return Err(bad()),
    };
    u32::from_str_radix(&full, 16).map_err(|_| bad())
}

#[derive(clap::Args)]
pub struct Source {
    /// File with the text ("-" reads stdin). One trailing line break is removed.
    #[arg(required_unless_present = "text", conflicts_with = "text")]
    input: Option<PathBuf>,
    /// The text itself, used as given.
    #[arg(short, long)]
    text: Option<String>,
    /// Error correction level.
    #[arg(short, long, value_enum, default_value = "medium")]
    ec: Ec,
    /// Smallest version (1-40, 21 to 177 modules per side); the text may need a larger one.
    #[arg(long, default_value_t = 1)]
    min_version: u8,
}

impl Source {
    fn text(&self) -> Result<String> {
        if let Some(text) = &self.text {
            return Ok(text.clone());
        }
        let path = self.input.as_deref().unwrap_or(Path::new("-"));
        let mut text = read_text(path, QR_MAX_INPUT + 2)?;
        if text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        Ok(text)
    }
    fn options(&self) -> api::QrOptions {
        api::QrOptions {
            ec_level: match self.ec {
                Ec::Low => api::EcLevel::Low,
                Ec::Medium => api::EcLevel::Medium,
                Ec::Quartile => api::EcLevel::Quartile,
                Ec::High => api::EcLevel::High,
            },
            min_version: self.min_version,
        }
    }
}

#[derive(clap::Args)]
pub struct Look {
    /// Pixels per module (1-64).
    #[arg(long, default_value_t = 8)]
    scale: u32,
    /// Light modules around the code (0-16; scanners expect 4).
    #[arg(long, default_value_t = 4)]
    quiet_zone: u32,
    /// Dark module color: #rgb, #rrggbb or #rrggbbaa.
    #[arg(long, default_value = "#000000", value_parser = color)]
    dark: u32,
    /// Light module and background color, or "transparent".
    #[arg(long, default_value = "#ffffff", value_parser = color)]
    light: u32,
}

impl Look {
    fn style(&self) -> api::Style {
        api::Style {
            scale: self.scale,
            quiet_zone: self.quiet_zone,
            dark: self.dark,
            light: self.light,
        }
    }
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Print the symbol's version, size, segments and capacity as JSON.
    Info {
        #[command(flatten)]
        source: Source,
    },
    /// Write the QR code as an SVG image.
    Svg {
        #[command(flatten)]
        source: Source,
        #[command(flatten)]
        look: Look,
        /// Output file (create-new) or "-" for stdout.
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
    /// Write the QR code as a PNG image (at most 4096 pixels per edge).
    Png {
        #[command(flatten)]
        source: Source,
        #[command(flatten)]
        look: Look,
        /// Output file (create-new) or "-" for stdout.
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
    /// Print the QR code with Unicode block characters, for scanning off the screen.
    /// Light modules are drawn as blocks (for dark terminals); --invert for light ones.
    Terminal {
        #[command(flatten)]
        source: Source,
        /// Draw dark modules as blocks (terminals with a light background).
        #[arg(long)]
        invert: bool,
    },
}

/// Two module rows per text line with half blocks; a 2-module quiet zone, the least
/// most phone scanners accept on screen.
fn terminal(m: &api::QrMatrix, invert: bool) -> String {
    const Q: i64 = 2;
    let size = i64::from(m.size);
    let filled = |x: i64, y: i64| {
        let dark = (0..size).contains(&x)
            && (0..size).contains(&y)
            && m.modules[(y * size + x) as usize] == 1;
        dark == invert
    };
    let mut out = String::new();
    let mut y = -Q;
    while y < size + Q {
        for x in -Q..size + Q {
            out.push(match (filled(x, y), filled(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        out.push('\n');
        y += 2;
    }
    out
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "qr", VERSION)?;
    let b = bind::Qr::instantiate(&mut s, &c, &l).map_err(packaging)?;
    let api = b.api();
    match cmd {
        Cmd::Info { source } => {
            let m = api
                .call_encode(&mut s, &source.text()?, source.options())
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            let segments: Vec<_> = m
                .segments
                .iter()
                .map(|g| {
                    let mode = match g.mode {
                        api::DataMode::Numeric => "numeric",
                        api::DataMode::Alphanumeric => "alphanumeric",
                        api::DataMode::Byte => "byte",
                    };
                    json!({ "mode": mode, "bytes": g.bytes })
                })
                .collect();
            let ec = match m.ec_level {
                api::EcLevel::Low => "low",
                api::EcLevel::Medium => "medium",
                api::EcLevel::Quartile => "quartile",
                api::EcLevel::High => "high",
            };
            print_json(json!({
                "version": m.version, "ecLevel": ec, "size": m.size, "segments": segments,
                "dataBits": m.data_bits, "capacityBits": m.capacity_bits,
            }))?;
        }
        Cmd::Svg {
            source,
            look,
            output,
        } => {
            let svg = api
                .call_svg(&mut s, &source.text()?, source.options(), look.style())
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, svg.as_bytes())?;
        }
        Cmd::Png {
            source,
            look,
            output,
        } => {
            let png = api
                .call_png(&mut s, &source.text()?, source.options(), look.style())
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            write_output(&output, &png)?;
        }
        Cmd::Terminal { source, invert } => {
            let m = api
                .call_encode(&mut s, &source.text()?, source.options())
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            print_text(&terminal(&m, invert))?;
        }
    }
    Ok(Exit::Ok)
}

#[cfg(test)]
mod tests {
    use super::color;
    #[test]
    fn colors() {
        assert_eq!(color("#000"), Ok(0x000000ff));
        assert_eq!(color("1a2b3c"), Ok(0x1a2b3cff));
        assert_eq!(color("#1A2B3C80"), Ok(0x1a2b3c80));
        assert_eq!(color("Transparent"), Ok(0));
        assert!(color("#12345").is_err());
        assert!(color("#+12345").is_err());
        assert!(color("red").is_err());
    }
}
