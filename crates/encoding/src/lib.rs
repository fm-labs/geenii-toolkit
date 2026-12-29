//! Character-set decoding and encoding with the WHATWG Encoding Standard
//! (`encoding_rs`).
//!
//! Choices made explicit here instead of inheriting library defaults:
//! - BOM handling is an option, because WHATWG "decode" lets a BOM override the label.
//! - Replacement is counted per malformed sequence or unmappable character.
//! - `encoding_rs` has no UTF-16 encoder (the standard outputs UTF-8 for those
//!   labels), so UTF-16LE/BE output is encoded here.
//! - Unmappable characters: error, "?" or "&#N;", the last being encoding_rs's own
//!   (HTML form) behavior. Replacement text goes through the encoder, so stateful
//!   encodings such as ISO-2022-JP stay consistent.
//! - No guessing: only BOMs and UTF-8 validity are reported.
use encoding_rs::{DecoderResult, EncoderResult, Encoding, REPLACEMENT, UTF_16BE, UTF_16LE, UTF_8};
use toolkit_common::{
    check_input, ErrorCode, ToolkitError, ENCODING_MAX_INPUT, ENCODING_MAX_OUTPUT,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BomKind {
    Utf8,
    Utf16Le,
    Utf16Be,
}
impl BomKind {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Utf8 => b"\xEF\xBB\xBF",
            Self::Utf16Le => b"\xFF\xFE",
            Self::Utf16Be => b"\xFE\xFF",
        }
    }
    fn encoding(self) -> &'static Encoding {
        match self {
            Self::Utf8 => UTF_8,
            Self::Utf16Le => UTF_16LE,
            Self::Utf16Be => UTF_16BE,
        }
    }
    fn detect(input: &[u8]) -> Option<Self> {
        [Self::Utf8, Self::Utf16Le, Self::Utf16Be]
            .into_iter()
            .find(|b| input.starts_with(b.bytes()))
    }
    fn for_encoding(e: &'static Encoding) -> Option<Self> {
        [Self::Utf8, Self::Utf16Le, Self::Utf16Be]
            .into_iter()
            .find(|b| b.encoding() == e)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodePolicy {
    Strict,
    Replace,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BomHandling {
    Sniff,
    Remove,
    Keep,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodePolicy {
    Strict,
    QuestionMark,
    HtmlReference,
}
#[derive(Clone, Copy, Debug)]
pub struct DecodeOptions {
    pub policy: DecodePolicy,
    pub bom: BomHandling,
}
#[derive(Clone, Copy, Debug)]
pub struct EncodeOptions {
    pub policy: EncodePolicy,
    pub write_bom: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    pub encoding: &'static str,
    pub bom: Option<BomKind>,
    pub bom_removed: bool,
    pub replacements: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub encoding: &'static str,
    pub bom_written: bool,
    pub replacements: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BomInfo {
    pub bom: Option<BomKind>,
    pub bom_length: u32,
    pub valid_utf8: bool,
    pub utf8_error_offset: Option<u32>,
    pub ascii_only: bool,
}

/// Every WHATWG encoding except "replacement" (which cannot decode text).
pub static ENCODINGS: [&Encoding; 39] = [
    UTF_8,
    encoding_rs::IBM866,
    encoding_rs::ISO_8859_2,
    encoding_rs::ISO_8859_3,
    encoding_rs::ISO_8859_4,
    encoding_rs::ISO_8859_5,
    encoding_rs::ISO_8859_6,
    encoding_rs::ISO_8859_7,
    encoding_rs::ISO_8859_8,
    encoding_rs::ISO_8859_8_I,
    encoding_rs::ISO_8859_10,
    encoding_rs::ISO_8859_13,
    encoding_rs::ISO_8859_14,
    encoding_rs::ISO_8859_15,
    encoding_rs::ISO_8859_16,
    encoding_rs::KOI8_R,
    encoding_rs::KOI8_U,
    encoding_rs::MACINTOSH,
    encoding_rs::WINDOWS_874,
    encoding_rs::WINDOWS_1250,
    encoding_rs::WINDOWS_1251,
    encoding_rs::WINDOWS_1252,
    encoding_rs::WINDOWS_1253,
    encoding_rs::WINDOWS_1254,
    encoding_rs::WINDOWS_1255,
    encoding_rs::WINDOWS_1256,
    encoding_rs::WINDOWS_1257,
    encoding_rs::WINDOWS_1258,
    encoding_rs::X_MAC_CYRILLIC,
    encoding_rs::GBK,
    encoding_rs::GB18030,
    encoding_rs::BIG5,
    encoding_rs::EUC_JP,
    encoding_rs::ISO_2022_JP,
    encoding_rs::SHIFT_JIS,
    encoding_rs::EUC_KR,
    UTF_16BE,
    UTF_16LE,
    encoding_rs::X_USER_DEFINED,
];

/// Resolve a WHATWG label (case-insensitive, surrounding ASCII whitespace ignored).
pub fn resolve(label: &str) -> Result<&'static Encoding, ToolkitError> {
    if label.len() > 64 {
        return Err(ToolkitError::invalid("Encoding label is too long"));
    }
    match Encoding::for_label(label.as_bytes()) {
        None => Err(ToolkitError::new(
            ErrorCode::UnsupportedFormat,
            format!("Unknown encoding label {label:?}"),
        )),
        Some(e) if e == REPLACEMENT => Err(ToolkitError::new(
            ErrorCode::UnsupportedFormat,
            format!("Label {label:?} names the \"replacement\" encoding, which cannot decode text"),
        )),
        Some(e) => Ok(e),
    }
}

fn output_limit(len: usize) -> Result<(), ToolkitError> {
    if len > ENCODING_MAX_OUTPUT {
        Err(ToolkitError::limit(format!(
            "Output exceeds {ENCODING_MAX_OUTPUT} bytes"
        )))
    } else {
        Ok(())
    }
}

const CHUNK: usize = 64 * 1024;

pub fn decode(input: &[u8], label: &str, options: DecodeOptions) -> Result<Decoded, ToolkitError> {
    check_input(input.len(), ENCODING_MAX_INPUT)?;
    let encoding = resolve(label)?;
    let bom = BomKind::detect(input);
    let (encoding, skip) = match (options.bom, bom) {
        (BomHandling::Sniff, Some(b)) => (b.encoding(), b.bytes().len()),
        (BomHandling::Remove, Some(b)) if b.encoding() == encoding => (encoding, b.bytes().len()),
        _ => (encoding, 0),
    };
    let mut decoder = encoding.new_decoder_without_bom_handling();
    let body = &input[skip..];
    let mut text = String::new();
    let mut replacements = 0u32;
    let mut consumed = 0usize;
    // At least one (possibly empty) final chunk so the decoder always sees `last`.
    let chunks: Vec<&[u8]> = if body.is_empty() {
        vec![body]
    } else {
        body.chunks(CHUNK).collect()
    };
    for (i, chunk) in chunks.iter().enumerate() {
        let last = i + 1 == chunks.len();
        let mut src = *chunk;
        loop {
            // Reserve what this chunk can produce, never more than the cap allows.
            let need = decoder
                .max_utf8_buffer_length_without_replacement(src.len())
                .unwrap_or(usize::MAX);
            text.reserve(need.min(ENCODING_MAX_OUTPUT.saturating_sub(text.len()) + 4));
            let (result, read) = decoder.decode_to_string_without_replacement(src, &mut text, last);
            output_limit(text.len())?;
            consumed += read;
            src = &src[read..];
            match result {
                DecoderResult::InputEmpty => break,
                DecoderResult::OutputFull => {
                    if text.len() >= ENCODING_MAX_OUTPUT {
                        return Err(ToolkitError::limit(format!(
                            "Output exceeds {ENCODING_MAX_OUTPUT} bytes"
                        )));
                    }
                }
                DecoderResult::Malformed(bad, extra) => {
                    let at = skip + consumed - extra as usize - bad as usize;
                    if options.policy == DecodePolicy::Strict {
                        return Err(ToolkitError::malformed(format!(
                            "Invalid {} byte sequence",
                            encoding.name()
                        ))
                        .at(at));
                    }
                    text.push('\u{FFFD}');
                    replacements += 1;
                }
            }
        }
    }
    Ok(Decoded {
        text,
        encoding: encoding.name(),
        bom,
        bom_removed: skip > 0,
        replacements,
    })
}

/// UTF-16 output, which encoding_rs does not provide. Every Unicode scalar is representable.
fn encode_utf16(text: &str, little_endian: bool, out: &mut Vec<u8>) -> Result<(), ToolkitError> {
    output_limit(out.len() + text.encode_utf16().count() * 2)?;
    for unit in text.encode_utf16() {
        out.extend_from_slice(&if little_endian {
            unit.to_le_bytes()
        } else {
            unit.to_be_bytes()
        });
    }
    Ok(())
}

pub fn encode(text: &str, label: &str, options: EncodeOptions) -> Result<Encoded, ToolkitError> {
    check_input(text.len(), ENCODING_MAX_INPUT)?;
    let encoding = resolve(label)?;
    let mut bytes = Vec::new();
    if options.write_bom {
        let Some(bom) = BomKind::for_encoding(encoding) else {
            return Err(ToolkitError::invalid(format!(
                "{} has no byte-order mark",
                encoding.name()
            )));
        };
        bytes.extend_from_slice(bom.bytes());
    }
    if encoding == UTF_16LE || encoding == UTF_16BE {
        encode_utf16(text, encoding == UTF_16LE, &mut bytes)?;
        return Ok(Encoded {
            bytes,
            encoding: encoding.name(),
            bom_written: options.write_bom,
            replacements: 0,
        });
    }
    let mut encoder = encoding.new_encoder();
    let mut replacements = 0u32;
    let mut consumed = 0usize;
    let mut src = text;
    let mut replacement = String::new();
    loop {
        let need = encoder
            .max_buffer_length_from_utf8_without_replacement(src.len())
            .unwrap_or(usize::MAX);
        bytes.reserve(need.min(ENCODING_MAX_OUTPUT.saturating_sub(bytes.len()) + 16));
        let (result, read) =
            encoder.encode_from_utf8_to_vec_without_replacement(src, &mut bytes, true);
        output_limit(bytes.len())?;
        match result {
            EncoderResult::InputEmpty => break,
            EncoderResult::OutputFull => {
                if bytes.len() >= ENCODING_MAX_OUTPUT {
                    return Err(ToolkitError::limit(format!(
                        "Output exceeds {ENCODING_MAX_OUTPUT} bytes"
                    )));
                }
                consumed += read;
                src = &src[read..];
            }
            EncoderResult::Unmappable(c) => {
                let at = consumed + read - c.len_utf8();
                replacement.clear();
                match options.policy {
                    EncodePolicy::Strict => {
                        return Err(ToolkitError::invalid(format!(
                            "{:?} (U+{:04X}) cannot be represented in {}",
                            c,
                            c as u32,
                            encoding.name()
                        ))
                        .at(at));
                    }
                    EncodePolicy::QuestionMark => replacement.push('?'),
                    EncodePolicy::HtmlReference => {
                        replacement.push_str(&format!("&#{};", c as u32))
                    }
                }
                replacements += 1;
                // Through the encoder (not raw bytes), so stateful encodings stay correct.
                let mut rest = replacement.as_str();
                while !rest.is_empty() {
                    bytes.reserve(16);
                    let (r, n) = encoder
                        .encode_from_utf8_to_vec_without_replacement(rest, &mut bytes, false);
                    rest = &rest[n..];
                    if let EncoderResult::Unmappable(_) = r {
                        return Err(ToolkitError::new(
                            ErrorCode::InternalError,
                            "Replacement text is unmappable",
                        ));
                    }
                }
                consumed += read;
                src = &src[read..];
            }
        }
    }
    Ok(Encoded {
        bytes,
        encoding: encoding.name(),
        bom_written: options.write_bom,
        replacements,
    })
}

pub fn transcode(
    input: &[u8],
    from: &str,
    to: &str,
    decode_options: DecodeOptions,
    encode_options: EncodeOptions,
) -> Result<Encoded, ToolkitError> {
    // Validate the target label before decoding up to 16 MiB.
    resolve(to)?;
    let decoded = decode(input, from, decode_options)?;
    let mut encoded = encode(&decoded.text, to, encode_options)?;
    encoded.replacements += decoded.replacements;
    Ok(encoded)
}

pub fn inspect_bom(input: &[u8]) -> Result<BomInfo, ToolkitError> {
    check_input(input.len(), ENCODING_MAX_INPUT)?;
    let bom = BomKind::detect(input);
    let bom_length = bom.map_or(0, |b| b.bytes().len());
    let body = if bom == Some(BomKind::Utf8) {
        &input[3..]
    } else {
        input
    };
    let (valid_utf8, utf8_error_offset) = match std::str::from_utf8(body) {
        Ok(_) => (true, None),
        Err(e) => (
            false,
            u32::try_from(e.valid_up_to() + (input.len() - body.len())).ok(),
        ),
    };
    Ok(BomInfo {
        bom,
        bom_length: bom_length as u32,
        valid_utf8,
        utf8_error_offset,
        ascii_only: input.is_ascii(),
    })
}

/// Canonical names of every supported encoding (all can be encoded by this module).
pub fn list_encodings() -> Vec<&'static str> {
    ENCODINGS.iter().map(|e| e.name()).collect()
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "encoding" });
    use exports::api::{
        BomHandling, BomInfo, BomKind, DecodeOptions, DecodePolicy, DecodeResult, EncodeOptions,
        EncodePolicy, EncodeResult, EncodingInfo, Guest, ToolkitError,
    };
    toolkit_common::wit_error!(exports::api);

    fn bom(b: super::BomKind) -> BomKind {
        match b {
            super::BomKind::Utf8 => BomKind::Utf8,
            super::BomKind::Utf16Le => BomKind::Utf16le,
            super::BomKind::Utf16Be => BomKind::Utf16be,
        }
    }
    fn dopts(o: DecodeOptions) -> super::DecodeOptions {
        super::DecodeOptions {
            policy: match o.policy {
                DecodePolicy::Strict => super::DecodePolicy::Strict,
                DecodePolicy::Replace => super::DecodePolicy::Replace,
            },
            bom: match o.bom {
                BomHandling::Sniff => super::BomHandling::Sniff,
                BomHandling::Remove => super::BomHandling::Remove,
                BomHandling::Keep => super::BomHandling::Keep,
            },
        }
    }
    fn eopts(o: EncodeOptions) -> super::EncodeOptions {
        super::EncodeOptions {
            policy: match o.policy {
                EncodePolicy::Strict => super::EncodePolicy::Strict,
                EncodePolicy::QuestionMark => super::EncodePolicy::QuestionMark,
                EncodePolicy::HtmlReference => super::EncodePolicy::HtmlReference,
            },
            write_bom: o.write_bom,
        }
    }
    fn encoded(e: super::Encoded) -> EncodeResult {
        EncodeResult {
            bytes: e.bytes,
            encoding: e.encoding.into(),
            bom_written: e.bom_written,
            replacements: e.replacements,
        }
    }

    struct Component;
    impl Guest for Component {
        fn decode(
            input: Vec<u8>,
            label: String,
            options: DecodeOptions,
        ) -> Result<DecodeResult, ToolkitError> {
            let d = super::decode(&input, &label, dopts(options))?;
            Ok(DecodeResult {
                text: d.text,
                encoding: d.encoding.into(),
                bom: d.bom.map(bom),
                bom_removed: d.bom_removed,
                replacements: d.replacements,
            })
        }
        fn encode(
            text: String,
            label: String,
            options: EncodeOptions,
        ) -> Result<EncodeResult, ToolkitError> {
            Ok(encoded(super::encode(&text, &label, eopts(options))?))
        }
        fn transcode(
            input: Vec<u8>,
            from_label: String,
            to_label: String,
            decode_options: DecodeOptions,
            encode_options: EncodeOptions,
        ) -> Result<EncodeResult, ToolkitError> {
            Ok(encoded(super::transcode(
                &input,
                &from_label,
                &to_label,
                dopts(decode_options),
                eopts(encode_options),
            )?))
        }
        fn inspect_bom(input: Vec<u8>) -> Result<BomInfo, ToolkitError> {
            let i = super::inspect_bom(&input)?;
            Ok(BomInfo {
                bom: i.bom.map(bom),
                bom_length: i.bom_length,
                valid_utf8: i.valid_utf8,
                utf8_error_offset: i.utf8_error_offset,
                ascii_only: i.ascii_only,
            })
        }
        fn list_encodings() -> Vec<EncodingInfo> {
            super::list_encodings()
                .into_iter()
                .map(|name| EncodingInfo {
                    name: name.into(),
                    can_encode: true,
                })
                .collect()
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRICT: DecodeOptions = DecodeOptions {
        policy: DecodePolicy::Strict,
        bom: BomHandling::Sniff,
    };
    const REPLACE: DecodeOptions = DecodeOptions {
        policy: DecodePolicy::Replace,
        bom: BomHandling::Sniff,
    };
    const ESTRICT: EncodeOptions = EncodeOptions {
        policy: EncodePolicy::Strict,
        write_bom: false,
    };

    #[test]
    fn legacy_round_trips() {
        // windows-1252: 0x80 is €, 0xE9 is é. "latin1" is a WHATWG label for windows-1252.
        let d = decode(b"caf\xE9 \x80", "latin1", STRICT).unwrap();
        assert_eq!((d.text.as_str(), d.encoding), ("café €", "windows-1252"));
        assert_eq!(
            encode("café €", "windows-1252", ESTRICT).unwrap().bytes,
            b"caf\xE9 \x80"
        );
        // ISO-8859-2: 0xB1 is ą, 0xE6 is ć.
        assert_eq!(
            decode(b"\xB1\xE6", "iso-8859-2", STRICT).unwrap().text,
            "ąć"
        );
        assert_eq!(
            encode("ąć", "ISO-8859-2", ESTRICT).unwrap().bytes,
            b"\xB1\xE6"
        );
        // Shift_JIS: 日本 = 93 FA 96 7B.
        assert_eq!(
            decode(b"\x93\xFA\x96\x7B", "shift_jis", STRICT)
                .unwrap()
                .text,
            "日本"
        );
        assert_eq!(
            encode("日本", "sjis", ESTRICT).unwrap().bytes,
            b"\x93\xFA\x96\x7B"
        );
        // Every listed encoding round-trips ASCII.
        for name in list_encodings() {
            let e = encode("Hello, 123", name, ESTRICT).unwrap();
            assert_eq!(
                decode(&e.bytes, name, STRICT).unwrap().text,
                "Hello, 123",
                "{name}"
            );
        }
        assert_eq!(list_encodings().len(), 39);
    }

    #[test]
    fn utf16_encoder_and_bom() {
        let le = encode(
            "A😀",
            "utf-16le",
            EncodeOptions {
                policy: EncodePolicy::Strict,
                write_bom: true,
            },
        )
        .unwrap();
        assert_eq!(le.bytes, b"\xFF\xFEA\x00\x3D\xD8\x00\xDE");
        let be = encode("A", "UTF-16BE", ESTRICT).unwrap();
        assert_eq!(be.bytes, b"\x00A");
        assert_eq!(decode(&le.bytes, "utf-16le", STRICT).unwrap().text, "A😀");
        assert!(encode(
            "A",
            "windows-1252",
            EncodeOptions {
                policy: EncodePolicy::Strict,
                write_bom: true
            }
        )
        .is_err());
        let utf8 = encode(
            "é",
            "utf-8",
            EncodeOptions {
                policy: EncodePolicy::Strict,
                write_bom: true,
            },
        )
        .unwrap();
        assert_eq!(utf8.bytes, b"\xEF\xBB\xBF\xC3\xA9");
    }

    #[test]
    fn bom_handling_modes() {
        let input = b"\xEF\xBB\xBFhi";
        // sniff: the UTF-8 BOM overrides a windows-1252 label.
        let s = decode(input, "windows-1252", STRICT).unwrap();
        assert_eq!(
            (s.text.as_str(), s.encoding, s.bom_removed),
            ("hi", "UTF-8", true)
        );
        // remove: only a BOM of the label's own encoding is removed.
        let r = decode(
            input,
            "windows-1252",
            DecodeOptions {
                bom: BomHandling::Remove,
                ..STRICT
            },
        )
        .unwrap();
        assert_eq!((r.text.as_str(), r.bom), ("ï»¿hi", Some(BomKind::Utf8)));
        let r = decode(
            input,
            "utf-8",
            DecodeOptions {
                bom: BomHandling::Remove,
                ..STRICT
            },
        )
        .unwrap();
        assert_eq!(r.text, "hi");
        // keep: U+FEFF stays.
        let k = decode(
            input,
            "utf-8",
            DecodeOptions {
                bom: BomHandling::Keep,
                ..STRICT
            },
        )
        .unwrap();
        assert_eq!((k.text.as_str(), k.bom_removed), ("\u{FEFF}hi", false));
        assert_eq!(decode(b"\xFF\xFEh\x00", "utf-8", STRICT).unwrap().text, "h");
    }

    #[test]
    fn strict_vs_replace_and_offsets() {
        let bad = b"ok\xFFok\xC3";
        let e = decode(bad, "utf-8", STRICT).unwrap_err();
        assert_eq!((e.code, e.offset), (ErrorCode::MalformedData, Some(2)));
        let d = decode(bad, "utf-8", REPLACE).unwrap();
        assert_eq!(
            (d.text.as_str(), d.replacements),
            ("ok\u{FFFD}ok\u{FFFD}", 2)
        );
        // Offset includes a removed BOM.
        let e = decode(b"\xEF\xBB\xBFab\x80", "utf-8", STRICT).unwrap_err();
        assert_eq!(e.offset, Some(5));
        // Unpaired UTF-16 surrogate.
        let e = decode(b"a\x00\x00\xD8b\x00", "utf-16le", STRICT).unwrap_err();
        assert_eq!(e.code, ErrorCode::MalformedData);
        assert_eq!(
            decode(b"a\x00\x00\xD8b\x00", "utf-16le", REPLACE)
                .unwrap()
                .text,
            "a\u{FFFD}b"
        );
        // Odd trailing byte in UTF-16.
        assert_eq!(
            decode(b"a\x00b", "utf-16le", REPLACE).unwrap().replacements,
            1
        );
    }

    #[test]
    fn unmappable_characters() {
        let e = encode("añ€😀", "iso-8859-2", ESTRICT).unwrap_err();
        assert_eq!((e.code, e.offset), (ErrorCode::InvalidInput, Some(1)));
        let q = encode(
            "a😀b",
            "windows-1252",
            EncodeOptions {
                policy: EncodePolicy::QuestionMark,
                write_bom: false,
            },
        )
        .unwrap();
        assert_eq!((q.bytes.as_slice(), q.replacements), (&b"a?b"[..], 1));
        let h = encode(
            "a😀b",
            "windows-1252",
            EncodeOptions {
                policy: EncodePolicy::HtmlReference,
                write_bom: false,
            },
        )
        .unwrap();
        assert_eq!(h.bytes, b"a&#128512;b");
        // Stateful ISO-2022-JP: the replacement is emitted in ASCII state.
        let j = encode(
            "日😀本",
            "iso-2022-jp",
            EncodeOptions {
                policy: EncodePolicy::QuestionMark,
                write_bom: false,
            },
        )
        .unwrap();
        assert_eq!(
            decode(&j.bytes, "iso-2022-jp", STRICT).unwrap().text,
            "日?本"
        );
    }

    #[test]
    fn labels_transcode_and_inspect() {
        assert_eq!(resolve(" ASCII ").unwrap().name(), "windows-1252");
        assert_eq!(
            resolve("nope").unwrap_err().code,
            ErrorCode::UnsupportedFormat
        );
        assert_eq!(
            resolve("iso-2022-kr").unwrap_err().code,
            ErrorCode::UnsupportedFormat
        ); // → replacement
        let t = transcode(b"\xE9t\xE9", "windows-1252", "utf-16be", STRICT, ESTRICT).unwrap();
        assert_eq!(t.bytes, b"\x00\xE9\x00t\x00\xE9");
        assert!(transcode(b"x", "utf-8", "bogus", STRICT, ESTRICT).is_err());
        let i = inspect_bom(b"\xEF\xBB\xBFok\xFF").unwrap();
        assert_eq!(
            (
                i.bom,
                i.bom_length,
                i.valid_utf8,
                i.utf8_error_offset,
                i.ascii_only
            ),
            (Some(BomKind::Utf8), 3, false, Some(5), false)
        );
        let i = inspect_bom(b"plain").unwrap();
        assert_eq!((i.bom, i.valid_utf8, i.ascii_only), (None, true, true));
        assert_eq!(
            inspect_bom(b"\xFE\xFF\x00a").unwrap().bom,
            Some(BomKind::Utf16Be)
        );
        assert_eq!(decode(b"", "utf-8", STRICT).unwrap().text, "");
    }

    #[test]
    fn limits() {
        let big = vec![b'a'; ENCODING_MAX_INPUT + 1];
        assert_eq!(
            decode(&big, "utf-8", STRICT).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
        // 16 MiB of 0x80 decodes to "€" × 16 Mi = 48 MiB of UTF-8: over the output cap.
        let euros = vec![0x80u8; ENCODING_MAX_INPUT];
        assert_eq!(
            decode(&euros, "windows-1252", STRICT).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
        // 16 MiB of ASCII to UTF-16 is exactly 32 MiB: allowed; one more BOM is not.
        let ascii = "a".repeat(ENCODING_MAX_INPUT);
        assert_eq!(
            encode(&ascii, "utf-16le", ESTRICT).unwrap().bytes.len(),
            ENCODING_MAX_OUTPUT
        );
        assert_eq!(
            encode(
                &ascii,
                "utf-16le",
                EncodeOptions {
                    policy: EncodePolicy::Strict,
                    write_bom: true
                }
            )
            .unwrap_err()
            .code,
            ErrorCode::LimitExceeded
        );
    }
}
