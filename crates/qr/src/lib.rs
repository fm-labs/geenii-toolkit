//! QR code (ISO/IEC 18004 Model 2) generation: the module matrix, an SVG and a PNG.
//!
//! The `qrcode` crate builds the symbol (Reed-Solomon codewords, mask selection). This
//! module chooses the segments itself: `qrcode`'s parser would put UTF-8 byte pairs that
//! look like Shift JIS into Kanji mode, and readers would then show other characters
//! (for example "日本" would not read back as "日本"). Text is
//! encoded as numeric, alphanumeric and byte segments only, with the UTF-8 bytes as they
//! are and no ECI header (what common generators do; readers detect UTF-8).
use qrcode::bits::Bits;
use qrcode::optimize::{total_encoded_len, Optimizer, Parser, Segment};
use qrcode::types::Mode;
use qrcode::{Color, EcLevel as QrEc, QrCode, Version};
use toolkit_common::{
    check_input, ToolkitError, QR_MAX_EDGE, QR_MAX_INPUT, QR_MAX_QUIET_ZONE, QR_MAX_SCALE,
};

pub const MAX_VERSION: u8 = 40;

/// Error correction level: share of codewords that can be restored (about 7, 15, 25, 30 %).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EcLevel {
    Low,
    Medium,
    Quartile,
    High,
}

impl EcLevel {
    fn qr(self) -> QrEc {
        match self {
            Self::Low => QrEc::L,
            Self::Medium => QrEc::M,
            Self::Quartile => QrEc::Q,
            Self::High => QrEc::H,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Low => "low (L)",
            Self::Medium => "medium (M)",
            Self::Quartile => "quartile (Q)",
            Self::High => "high (H)",
        }
    }
    /// Bytes a version-40 symbol holds in byte mode (ISO/IEC 18004 table 7).
    pub fn max_bytes(self) -> u32 {
        match self {
            Self::Low => 2953,
            Self::Medium => 2331,
            Self::Quartile => 1663,
            Self::High => 1273,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub ec_level: EcLevel,
    /// Smallest version (1..=40) to use; the text may need a larger one.
    pub min_version: u8,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            ec_level: EcLevel::Medium,
            min_version: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataMode {
    Numeric,
    Alphanumeric,
    Byte,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentInfo {
    pub mode: DataMode,
    /// Input bytes in this segment.
    pub bytes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Matrix {
    pub version: u8,
    pub ec_level: EcLevel,
    /// Modules per side, without the quiet zone (4 × version + 17).
    pub size: u32,
    /// `size × size`, row by row; 1 = dark, 0 = light.
    pub modules: Vec<u8>,
    pub segments: Vec<SegmentInfo>,
    /// Bits used by the segments (mode indicators and lengths included).
    pub data_bits: u32,
    /// Data bits the version holds at this error correction level.
    pub capacity_bits: u32,
}

impl Matrix {
    pub fn dark(&self, x: u32, y: u32) -> bool {
        self.modules[(y * self.size + x) as usize] == 1
    }
}

/// Colors are 0xRRGGBBAA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// Pixels per module, 1..=64.
    pub scale: u32,
    /// Light modules on each side, 0..=16 (the standard asks for 4).
    pub quiet_zone: u32,
    pub dark: u32,
    pub light: u32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            scale: 8,
            quiet_zone: 4,
            dark: 0x0000_00ff,
            light: 0xffff_ffff,
        }
    }
}

fn check_options(text: &str, options: Options) -> Result<(), ToolkitError> {
    check_input(text.len(), QR_MAX_INPUT)?;
    if text.is_empty() {
        return Err(ToolkitError::invalid("Enter some text to encode"));
    }
    if !(1..=MAX_VERSION).contains(&options.min_version) {
        return Err(ToolkitError::invalid(format!(
            "Minimum version must be 1 to {MAX_VERSION}; got {}",
            options.min_version
        )));
    }
    Ok(())
}

/// Numeric, alphanumeric and byte segments; never Kanji (see the module comment).
fn segments(data: &[u8], version: Version) -> Vec<Segment> {
    let parsed = Parser::new(data).map(|s| match s.mode {
        Mode::Kanji => Segment {
            mode: Mode::Byte,
            ..s
        },
        _ => s,
    });
    Optimizer::new(parsed, version).collect()
}

/// Builds the smallest symbol of at least `options.min_version` that holds `text`.
pub fn encode(text: &str, options: Options) -> Result<Matrix, ToolkitError> {
    check_options(text, options)?;
    let data = text.as_bytes();
    let ec = options.ec_level.qr();
    for v in options.min_version..=MAX_VERSION {
        let version = Version::Normal(i16::from(v));
        let segs = segments(data, version);
        let data_bits = total_encoded_len(&segs, version);
        let mut bits = Bits::new(version);
        let capacity_bits = bits
            .max_len(ec)
            .map_err(|e| ToolkitError::internal(format!("QR capacity: {e}")))?;
        if data_bits > capacity_bits {
            continue;
        }
        // Byte segments longer than 255 bytes need version 10+ (16-bit length): DataTooLong.
        if bits.push_segments(data, segs.iter().copied()).is_err()
            || bits.push_terminator(ec).is_err()
        {
            continue;
        }
        let code = QrCode::with_bits(bits, ec)
            .map_err(|e| ToolkitError::internal(format!("QR encoding failed: {e}")))?;
        let size = code.width() as u32;
        let modules = code
            .to_colors()
            .into_iter()
            .map(|c| u8::from(c == Color::Dark))
            .collect();
        return Ok(Matrix {
            version: v,
            ec_level: options.ec_level,
            size,
            modules,
            segments: segs
                .iter()
                .map(|s| SegmentInfo {
                    mode: match s.mode {
                        Mode::Numeric => DataMode::Numeric,
                        Mode::Alphanumeric => DataMode::Alphanumeric,
                        _ => DataMode::Byte,
                    },
                    bytes: (s.end - s.begin) as u32,
                })
                .collect(),
            data_bits: data_bits as u32,
            capacity_bits: capacity_bits as u32,
        });
    }
    let level = options.ec_level;
    let at_least = if options.min_version > 1 {
        format!(" (from version {})", options.min_version)
    } else {
        String::new()
    };
    Err(ToolkitError::limit(format!(
        "The text ({} bytes) does not fit in a QR code at error correction level {}{at_least}: \
         the largest one holds at most {} bytes of text (more for digits only or for \
         upper-case letters and digits). Shorten the text or choose a lower level.",
        data.len(),
        level.name(),
        level.max_bytes()
    )))
}

fn check_style(style: Style) -> Result<(), ToolkitError> {
    if !(1..=QR_MAX_SCALE).contains(&style.scale) {
        return Err(ToolkitError::invalid(format!(
            "Scale must be 1 to {QR_MAX_SCALE} pixels per module; got {}",
            style.scale
        )));
    }
    if style.quiet_zone > QR_MAX_QUIET_ZONE {
        return Err(ToolkitError::invalid(format!(
            "Quiet zone must be 0 to {QR_MAX_QUIET_ZONE} modules; got {}",
            style.quiet_zone
        )));
    }
    if style.dark & 0xff == 0 {
        return Err(ToolkitError::invalid(
            "The dark color must not be fully transparent",
        ));
    }
    if style.dark == style.light {
        return Err(ToolkitError::invalid("Dark and light colors must differ"));
    }
    Ok(())
}

/// Modules per side including the quiet zone.
fn total_modules(m: &Matrix, style: Style) -> u32 {
    m.size + 2 * style.quiet_zone
}

fn hex_rgb(color: u32) -> String {
    format!("#{:06x}", color >> 8)
}

/// " fill-opacity=…" for a translucent color, "" for an opaque one.
fn opacity(color: u32) -> String {
    let a = color & 0xff;
    if a == 0xff {
        return String::new();
    }
    let s = format!("{:.3}", f64::from(a) / 255.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!(" fill-opacity=\"{s}\"")
}

/// SVG 1.1 in module units (`viewBox`), `width`/`height` = modules × scale pixels. Dark
/// modules are one path of horizontal runs; a light background is omitted when it is
/// fully transparent. Deterministic; ends with a newline.
pub fn to_svg(m: &Matrix, style: Style) -> Result<String, ToolkitError> {
    check_style(style)?;
    let n = total_modules(m, style);
    let px = n * style.scale;
    let q = style.quiet_zone;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" width=\"{px}\" height=\"{px}\" \
         viewBox=\"0 0 {n} {n}\" shape-rendering=\"crispEdges\">\n"
    );
    if style.light & 0xff != 0 {
        out += &format!(
            "<rect width=\"{n}\" height=\"{n}\" fill=\"{}\"{}/>\n",
            hex_rgb(style.light),
            opacity(style.light)
        );
    }
    out += &format!(
        "<path fill=\"{}\"{} d=\"",
        hex_rgb(style.dark),
        opacity(style.dark)
    );
    for y in 0..m.size {
        let mut x = 0;
        while x < m.size {
            if !m.dark(x, y) {
                x += 1;
                continue;
            }
            let start = x;
            while x < m.size && m.dark(x, y) {
                x += 1;
            }
            let run = x - start;
            out += &format!("M{},{}h{run}v1h-{run}z", start + q, y + q);
        }
    }
    out += "\"/>\n</svg>\n";
    Ok(out)
}

/// 1-bit indexed PNG (palette: light, dark; tRNS only for translucent colors).
/// At most 4096 pixels per edge (`limit-exceeded`).
pub fn to_png(m: &Matrix, style: Style) -> Result<Vec<u8>, ToolkitError> {
    check_style(style)?;
    let n = total_modules(m, style);
    let px = n.saturating_mul(style.scale);
    if px > QR_MAX_EDGE {
        return Err(ToolkitError::limit(format!(
            "The image would be {px}×{px} pixels; maximum is {QR_MAX_EDGE} per edge. \
             Lower the scale or the quiet zone."
        )));
    }
    let row_bytes = (px as usize).div_ceil(8);
    let mut data = vec![0u8; row_bytes * px as usize];
    let q = style.quiet_zone;
    for y in 0..m.size {
        for x in 0..m.size {
            if !m.dark(x, y) {
                continue;
            }
            for dy in 0..style.scale {
                let row = ((y + q) * style.scale + dy) as usize * row_bytes;
                for dx in 0..style.scale {
                    let col = ((x + q) * style.scale + dx) as usize;
                    data[row + col / 8] |= 0x80 >> (col % 8);
                }
            }
        }
    }
    let rgb = |c: u32| [(c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8];
    let mut palette = rgb(style.light).to_vec();
    palette.extend_from_slice(&rgb(style.dark));
    let mut out = Vec::new();
    let png_err =
        |e: png::EncodingError| ToolkitError::internal(format!("PNG encoding failed: {e}"));
    {
        let mut encoder = png::Encoder::new(&mut out, px, px);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::One);
        encoder.set_palette(palette);
        if style.light & 0xff != 0xff || style.dark & 0xff != 0xff {
            encoder.set_trns(vec![style.light as u8, style.dark as u8]);
        }
        let mut writer = encoder.write_header().map_err(png_err)?;
        writer.write_image_data(&data).map_err(png_err)?;
        writer.finish().map_err(png_err)?;
    }
    Ok(out)
}

pub fn svg(text: &str, options: Options, style: Style) -> Result<String, ToolkitError> {
    check_style(style)?;
    to_svg(&encode(text, options)?, style)
}

pub fn png(text: &str, options: Options, style: Style) -> Result<Vec<u8>, ToolkitError> {
    check_style(style)?;
    to_png(&encode(text, options)?, style)
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "qr" });
    use exports::api::{
        DataMode, EcLevel, Guest, QrMatrix, QrOptions, Segment, Style, ToolkitError,
    };
    toolkit_common::wit_error!(exports::api);

    fn options(o: QrOptions) -> super::Options {
        super::Options {
            ec_level: match o.ec_level {
                EcLevel::Low => super::EcLevel::Low,
                EcLevel::Medium => super::EcLevel::Medium,
                EcLevel::Quartile => super::EcLevel::Quartile,
                EcLevel::High => super::EcLevel::High,
            },
            min_version: o.min_version,
        }
    }
    fn style(s: Style) -> super::Style {
        super::Style {
            scale: s.scale,
            quiet_zone: s.quiet_zone,
            dark: s.dark,
            light: s.light,
        }
    }

    struct Component;
    impl Guest for Component {
        fn encode(text: String, o: QrOptions) -> Result<QrMatrix, ToolkitError> {
            let ec_level = o.ec_level;
            let m = super::encode(&text, options(o))?;
            Ok(QrMatrix {
                version: m.version,
                ec_level,
                size: m.size,
                modules: m.modules,
                segments: m
                    .segments
                    .into_iter()
                    .map(|s| Segment {
                        mode: match s.mode {
                            super::DataMode::Numeric => DataMode::Numeric,
                            super::DataMode::Alphanumeric => DataMode::Alphanumeric,
                            super::DataMode::Byte => DataMode::Byte,
                        },
                        bytes: s.bytes,
                    })
                    .collect(),
                data_bits: m.data_bits,
                capacity_bits: m.capacity_bits,
            })
        }
        fn svg(text: String, o: QrOptions, s: Style) -> Result<String, ToolkitError> {
            Ok(super::svg(&text, options(o), style(s))?)
        }
        fn png(text: String, o: QrOptions, s: Style) -> Result<Vec<u8>, ToolkitError> {
            Ok(super::png(&text, options(o), style(s))?)
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;
    use toolkit_common::ErrorCode;

    /// Reads the symbol back with an independent decoder (rqrr) from a rendered bitmap.
    fn decode_bitmap(w: usize, dark: impl Fn(usize, usize) -> bool) -> (usize, String) {
        let mut img =
            rqrr::PreparedImage::prepare_from_greyscale(
                w,
                w,
                |x, y| {
                    if dark(x, y) {
                        0
                    } else {
                        255
                    }
                },
            );
        let grids = img.detect_grids();
        assert_eq!(grids.len(), 1, "expected exactly one QR code");
        let (meta, text) = grids[0].decode().expect("decodable");
        (meta.version.0, text)
    }

    fn decode_matrix(m: &Matrix) -> (usize, String) {
        // 4-module quiet zone, 4 px per module.
        let s = 4usize;
        let n = (m.size as usize + 8) * s;
        decode_bitmap(n, |x, y| {
            let (mx, my) = (x / s, y / s);
            (4..m.size as usize + 4).contains(&mx)
                && (4..m.size as usize + 4).contains(&my)
                && m.dark(mx as u32 - 4, my as u32 - 4)
        })
    }

    fn decode_png(bytes: &[u8]) -> (usize, String) {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND);
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!(info.width, info.height);
        let channels = info.color_type.samples();
        let w = info.width as usize;
        decode_bitmap(w, |x, y| buf[(y * w + x) * channels] < 128)
    }

    fn opts(ec_level: EcLevel) -> Options {
        Options {
            ec_level,
            min_version: 1,
        }
    }

    #[test]
    fn round_trips_through_an_independent_decoder() {
        for text in [
            "https://example.com/path?q=1",
            "HELLO WORLD 123",
            "0123456789012345678901234567890123456789",
            "Grüße 👋\nzweite Zeile",
            "日本語のテキスト", // would be Kanji mode in qrcode's own segmentation
            "WIFI:T:WPA;S:My Network;P:p@ss;;",
        ] {
            for level in [
                EcLevel::Low,
                EcLevel::Medium,
                EcLevel::Quartile,
                EcLevel::High,
            ] {
                let m = encode(text, opts(level)).unwrap();
                assert_eq!(m.size, u32::from(m.version) * 4 + 17);
                assert_eq!(m.modules.len(), (m.size * m.size) as usize);
                let (version, decoded) = decode_matrix(&m);
                assert_eq!(decoded, text, "{level:?}");
                assert_eq!(version, usize::from(m.version));
            }
        }
    }

    #[test]
    fn smallest_version_and_segments() {
        let m = encode("HELLO WORLD", opts(EcLevel::Quartile)).unwrap();
        assert_eq!(m.version, 1);
        assert_eq!(
            m.segments,
            [SegmentInfo {
                mode: DataMode::Alphanumeric,
                bytes: 11
            }]
        );
        // 4 mode + 9 length + 61 data bits; version 1-Q holds 13 codewords.
        assert_eq!((m.data_bits, m.capacity_bits), (74, 104));
        let m = encode("12345678901234567890", opts(EcLevel::Low)).unwrap();
        assert_eq!(m.segments[0].mode, DataMode::Numeric);
        let m = encode("日本", opts(EcLevel::Low)).unwrap();
        assert_eq!(
            m.segments,
            [SegmentInfo {
                mode: DataMode::Byte,
                bytes: 6
            }]
        );
        // Lower-case text is byte mode.
        assert_eq!(
            encode("hello", opts(EcLevel::Low)).unwrap().segments[0].mode,
            DataMode::Byte
        );
    }

    #[test]
    fn minimum_version() {
        let m = encode(
            "hi",
            Options {
                ec_level: EcLevel::Medium,
                min_version: 10,
            },
        )
        .unwrap();
        assert_eq!((m.version, m.size), (10, 57));
        assert_eq!(decode_matrix(&m).1, "hi");
        let m = encode(
            "hi",
            Options {
                ec_level: EcLevel::Medium,
                min_version: 40,
            },
        )
        .unwrap();
        assert_eq!(m.size, 177);
        for v in [0, 41] {
            let e = encode(
                "hi",
                Options {
                    ec_level: EcLevel::Medium,
                    min_version: v,
                },
            )
            .unwrap_err();
            assert_eq!(e.code, ErrorCode::InvalidInput);
        }
    }

    #[test]
    fn capacity_limits() {
        // Byte-mode capacity of version 40 at each level, exactly.
        for level in [
            EcLevel::Low,
            EcLevel::Medium,
            EcLevel::Quartile,
            EcLevel::High,
        ] {
            let max = level.max_bytes() as usize;
            let fits = "a".repeat(max);
            let m = encode(&fits, opts(level)).unwrap();
            assert_eq!(m.version, 40);
            let e = encode(&format!("{fits}a"), opts(level)).unwrap_err();
            assert_eq!(e.code, ErrorCode::LimitExceeded, "{level:?}");
            assert!(e.message.contains(&max.to_string()), "{}", e.message);
        }
        // Digits pack tighter: 7089 digits at L exceed the input cap; 4000 fit.
        assert_eq!(
            encode(&"7".repeat(4000), opts(EcLevel::Low))
                .unwrap()
                .segments[0]
                .mode,
            DataMode::Numeric
        );
        let e = encode(&"7".repeat(QR_MAX_INPUT + 1), opts(EcLevel::Low)).unwrap_err();
        assert_eq!(e.code, ErrorCode::LimitExceeded);
        assert_eq!(
            encode("", opts(EcLevel::Low)).unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn a_long_mixed_text_round_trips() {
        let text = "Order 1234567890 / ITEM-ABC-42: ".repeat(30) + "ünïcödé";
        let m = encode(&text, opts(EcLevel::Medium)).unwrap();
        assert!(m.version > 10);
        assert_eq!(decode_matrix(&m).1, text);
    }

    #[test]
    fn svg_output() {
        let m = encode("A", opts(EcLevel::Low)).unwrap();
        let svg = to_svg(&m, Style::default()).unwrap();
        assert!(svg.starts_with(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" width=\"232\" height=\"232\" viewBox=\"0 0 29 29\""
        ));
        assert!(svg.contains("<rect width=\"29\" height=\"29\" fill=\"#ffffff\"/>"));
        assert!(svg.contains("<path fill=\"#000000\" d=\"M4,4h7v1h-7z"));
        assert!(svg.ends_with("\"/>\n</svg>\n"));
        // Count dark modules drawn: the sum of run lengths.
        let d = svg
            .split(" d=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        let drawn: u32 = d
            .split('h')
            .skip(1)
            .step_by(2)
            .map(|s| s.split('v').next().unwrap().parse::<u32>().unwrap())
            .sum();
        assert_eq!(drawn, m.modules.iter().map(|&b| u32::from(b)).sum::<u32>());
        let s = Style {
            scale: 1,
            quiet_zone: 0,
            dark: 0x1a2b3c80,
            light: 0xffffff00,
        };
        let svg = to_svg(&m, s).unwrap();
        assert!(!svg.contains("<rect"));
        assert!(svg.contains("<path fill=\"#1a2b3c\" fill-opacity=\"0.502\" d=\"M0,0h7"));
        assert_eq!(svg, to_svg(&m, s).unwrap());
    }

    #[test]
    fn png_output_reads_back() {
        let text = "https://example.com/ü";
        let png = png(text, opts(EcLevel::Medium), Style::default()).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let decoder = png::Decoder::new(std::io::Cursor::new(&png));
        let reader = decoder.read_info().unwrap();
        let info = reader.info();
        assert_eq!((info.width, info.height), (33 * 8, 33 * 8)); // version 2 + 2×4
        assert_eq!(info.color_type, png::ColorType::Indexed);
        assert_eq!(info.bit_depth, png::BitDepth::One);
        assert!(info.trns.is_none());
        assert_eq!(decode_png(&png).1, text);
        // Odd scale (rows not a multiple of 8 pixels), colors, transparent background.
        let s = Style {
            scale: 3,
            quiet_zone: 2,
            dark: 0x003366ff,
            light: 0xffffff00,
        };
        let out = super::png(text, opts(EcLevel::High), s).unwrap();
        let decoder = png::Decoder::new(std::io::Cursor::new(&out));
        let reader = decoder.read_info().unwrap();
        assert_eq!(reader.info().trns.as_deref(), Some(&[0u8, 255][..]));
        assert_eq!(
            reader.info().palette.as_deref(),
            Some(&[255, 255, 255, 0, 0x33, 0x66][..])
        );
        // Deterministic.
        assert_eq!(out, super::png(text, opts(EcLevel::High), s).unwrap());
    }

    #[test]
    fn style_validation() {
        let m = encode("x", Options::default()).unwrap();
        let bad = |s: Style| to_png(&m, s).unwrap_err();
        let d = Style::default();
        assert_eq!(bad(Style { scale: 0, ..d }).code, ErrorCode::InvalidInput);
        assert_eq!(bad(Style { scale: 65, ..d }).code, ErrorCode::InvalidInput);
        assert_eq!(
            bad(Style {
                quiet_zone: 17,
                ..d
            })
            .code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            bad(Style {
                dark: 0x00000000,
                ..d
            })
            .code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            bad(Style {
                light: 0x000000ff,
                ..d
            })
            .code,
            ErrorCode::InvalidInput
        );
        // Version 40 (177 + 8 modules) × 23 px = 4255 px > 4096; × 22 = 4070 fits.
        let big = encode(
            "x",
            Options {
                ec_level: EcLevel::Low,
                min_version: 40,
            },
        )
        .unwrap();
        assert_eq!(
            to_png(&big, Style { scale: 23, ..d }).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
        let ok = to_png(&big, Style { scale: 22, ..d }).unwrap();
        assert_eq!(decode_png(&ok).1, "x");
        // SVG has no pixel limit.
        assert!(to_svg(&big, Style { scale: 64, ..d }).is_ok());
    }
}
