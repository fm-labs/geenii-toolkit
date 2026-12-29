//! RFC 4648 base64 (standard and URL-safe alphabets) and RFC 2397 `data:` URLs.
//!
//! The decoder is strict by default about everything that makes two encodings of the
//! same bytes differ (alphabet mixing, inexact padding, non-zero trailing bits) and
//! reports the UTF-8 byte offset of the first offending character. Base64 is an
//! encoding, not encryption: anyone can decode it.
use toolkit_common::{check_input, ToolkitError, BASE64_MAX_INPUT, BASE64_MAX_OUTPUT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alphabet {
    Standard,
    UrlSafe,
}

impl Alphabet {
    fn table(self) -> &'static [u8; 64] {
        match self {
            Self::Standard => b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
            Self::UrlSafe => b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::UrlSafe => "URL-safe",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeAlphabet {
    Standard,
    UrlSafe,
    /// Either alphabet, but not both in one input.
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Padding {
    /// Present or absent; when present it must be exact.
    Optional,
    Required,
    Forbidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodeOptions {
    pub alphabet: Alphabet,
    pub padding: bool,
    /// Characters per line ("\n" between lines); 0 = no wrapping.
    pub line_length: u32,
}

impl Default for EncodeOptions {
    fn default() -> Self {
        Self {
            alphabet: Alphabet::Standard,
            padding: true,
            line_length: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeOptions {
    pub alphabet: DecodeAlphabet,
    pub padding: Padding,
    pub ignore_whitespace: bool,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        Self {
            alphabet: DecodeAlphabet::Any,
            padding: Padding::Optional,
            ignore_whitespace: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub bytes: Vec<u8>,
    /// Standard when the input contains none of "+/-_".
    pub alphabet: Alphabet,
    pub padded: bool,
    /// Whitespace characters skipped.
    pub whitespace: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataUrl {
    pub media_type: String,
    pub base64: bool,
    pub bytes: Vec<u8>,
}

pub const MIN_LINE_LENGTH: u32 = 4;
pub const MAX_LINE_LENGTH: u32 = 1024;
pub const MAX_MEDIA_TYPE: usize = 255;
/// RFC 2397: a data URL without a media type means this.
pub const DEFAULT_DATA_MEDIA_TYPE: &str = "text/plain;charset=US-ASCII";
/// What `encode_data_url` writes for an empty media type.
pub const DEFAULT_ENCODE_MEDIA_TYPE: &str = "application/octet-stream";

/// Exact output length of `encode`, including line breaks (no trailing newline).
pub fn encoded_len(input_len: usize, padding: bool, line_length: u32) -> usize {
    let chars = if padding {
        input_len.div_ceil(3) * 4
    } else {
        input_len / 3 * 4 + [0, 2, 3][input_len % 3]
    };
    let breaks = match line_length {
        0 => 0,
        n if chars > 0 => (chars - 1) / n as usize,
        _ => 0,
    };
    chars + breaks
}

fn check_line_length(line_length: u32) -> Result<(), ToolkitError> {
    if line_length != 0 && !(MIN_LINE_LENGTH..=MAX_LINE_LENGTH).contains(&line_length) {
        return Err(ToolkitError::invalid(format!(
            "Line length must be 0 (no wrapping) or {MIN_LINE_LENGTH} to {MAX_LINE_LENGTH}; got {line_length}"
        )));
    }
    Ok(())
}

fn check_output(len: usize) -> Result<(), ToolkitError> {
    if len > BASE64_MAX_OUTPUT {
        return Err(ToolkitError::limit(format!(
            "Output would be {len} bytes; maximum is {BASE64_MAX_OUTPUT} bytes"
        )));
    }
    Ok(())
}

/// Appends the encoding of `input` to `out` (which must have room reserved by the caller).
fn encode_into(input: &[u8], options: EncodeOptions, out: &mut Vec<u8>) {
    let table = options.alphabet.table();
    let line = options.line_length as usize;
    let mut column = 0usize;
    let mut push = |c: u8| {
        if line != 0 && column == line {
            out.push(b'\n');
            column = 0;
        }
        out.push(c);
        column += 1;
    };
    for chunk in input.chunks(3) {
        let group = u32::from(chunk[0]) << 16
            | u32::from(chunk.get(1).copied().unwrap_or(0)) << 8
            | u32::from(chunk.get(2).copied().unwrap_or(0));
        let chars = chunk.len() + 1;
        for i in 0..4 {
            if i < chars {
                push(table[((group >> (18 - 6 * i)) & 63) as usize]);
            } else if options.padding {
                push(b'=');
            }
        }
    }
}

fn ascii_string(bytes: Vec<u8>) -> Result<String, ToolkitError> {
    String::from_utf8(bytes)
        .map_err(|_| ToolkitError::internal("Encoder produced non-ASCII output"))
}

pub fn encode(input: &[u8], options: EncodeOptions) -> Result<String, ToolkitError> {
    check_input(input.len(), BASE64_MAX_INPUT)?;
    check_line_length(options.line_length)?;
    let len = encoded_len(input.len(), options.padding, options.line_length);
    check_output(len)?;
    let mut out = Vec::with_capacity(len);
    encode_into(input, options, &mut out);
    debug_assert_eq!(out.len(), len);
    ascii_string(out)
}

fn is_whitespace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c')
}

fn describe(input: &str, offset: usize) -> String {
    match input[offset..].chars().next() {
        Some(c) if c.is_ascii_graphic() => format!("'{c}'"),
        Some(c) => format!("U+{:04X}", c as u32),
        None => "end of input".into(),
    }
}

/// `canonical`: non-zero bits after the last whole byte are an error (otherwise ignored,
/// as WHATWG "forgiving-base64 decode" does).
fn decode_impl(
    input: &str,
    options: DecodeOptions,
    canonical: bool,
) -> Result<Decoded, ToolkitError> {
    check_input(input.len(), BASE64_MAX_INPUT)?;
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3 + 3);
    let mut group = 0u32;
    let mut data = 0usize;
    let mut last_data = 0usize;
    let mut pads = 0usize;
    let mut first_pad = 0usize;
    let mut whitespace = 0u32;
    let mut used: Option<Alphabet> = None;

    for (i, &c) in bytes.iter().enumerate() {
        if is_whitespace(c) {
            if !options.ignore_whitespace {
                return Err(ToolkitError::malformed(format!(
                    "Whitespace ({}) is not allowed in strict mode",
                    describe(input, i)
                ))
                .at(i));
            }
            whitespace += 1;
            continue;
        }
        if c == b'=' {
            if pads == 0 {
                first_pad = i;
            }
            pads += 1;
            continue;
        }
        let (value, alphabet) = match c {
            b'A'..=b'Z' => (c - b'A', None),
            b'a'..=b'z' => (c - b'a' + 26, None),
            b'0'..=b'9' => (c - b'0' + 52, None),
            b'+' => (62, Some(Alphabet::Standard)),
            b'/' => (63, Some(Alphabet::Standard)),
            b'-' => (62, Some(Alphabet::UrlSafe)),
            b'_' => (63, Some(Alphabet::UrlSafe)),
            _ => {
                return Err(ToolkitError::malformed(format!(
                    "{} is not a base64 character",
                    describe(input, i)
                ))
                .at(i))
            }
        };
        if pads > 0 {
            return Err(ToolkitError::malformed("Data after '=' padding").at(i));
        }
        if let Some(a) = alphabet {
            let allowed = match options.alphabet {
                DecodeAlphabet::Standard => a == Alphabet::Standard,
                DecodeAlphabet::UrlSafe => a == Alphabet::UrlSafe,
                DecodeAlphabet::Any => used.is_none_or(|u| u == a),
            };
            if !allowed {
                let why = if options.alphabet == DecodeAlphabet::Any {
                    format!(
                        "the input already used the {} alphabet",
                        used.map_or("", Alphabet::name)
                    )
                } else {
                    format!("it belongs to the {} alphabet", a.name())
                };
                return Err(ToolkitError::malformed(format!(
                    "{} is not allowed: {why}",
                    describe(input, i)
                ))
                .at(i));
            }
            used = Some(a);
        }
        group = group << 6 | u32::from(value);
        data += 1;
        last_data = i;
        if data % 4 == 0 {
            out.extend_from_slice(&[(group >> 16) as u8, (group >> 8) as u8, group as u8]);
            group = 0;
        }
    }

    let rest = data % 4;
    let trailing_bits_clear = match rest {
        1 => {
            return Err(ToolkitError::malformed(
                "Truncated input: a single base64 character after the last group of 4 cannot encode a byte",
            )
            .at(last_data))
        }
        2 => {
            out.push((group >> 4) as u8);
            group & 0xf == 0
        }
        3 => {
            out.extend_from_slice(&[(group >> 10) as u8, (group >> 2) as u8]);
            group & 0x3 == 0
        }
        _ => true,
    };
    if canonical && !trailing_bits_clear {
        return Err(ToolkitError::malformed(
            "Non-canonical input: the last character has bits set that encode no data",
        )
        .at(last_data));
    }
    let expected_pads = (4 - rest) % 4;
    if pads > 0 {
        if options.padding == Padding::Forbidden {
            return Err(ToolkitError::malformed("'=' padding is not allowed").at(first_pad));
        }
        if pads != expected_pads {
            return Err(ToolkitError::malformed(format!(
                "Wrong padding: expected {expected_pads} '=' after {data} base64 character(s), found {pads}"
            ))
            .at(first_pad));
        }
    } else if expected_pads > 0 && options.padding == Padding::Required {
        return Err(ToolkitError::malformed(format!(
            "Missing padding: expected {expected_pads} '=' at the end"
        ))
        .at(input.len()));
    }
    Ok(Decoded {
        bytes: out,
        alphabet: used.unwrap_or(Alphabet::Standard),
        padded: pads > 0,
        whitespace,
    })
}

pub fn decode(input: &str, options: DecodeOptions) -> Result<Decoded, ToolkitError> {
    decode_impl(input, options, true)
}

/// RFC 2045 token character (printable ASCII except space and tspecials).
fn is_token(c: u8) -> bool {
    c.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?=".contains(&c)
}

/// "type/subtype" followed by any number of ";name=value", all RFC 2045 tokens.
/// Error offsets are byte positions in `media_type`.
pub fn check_media_type(media_type: &str) -> Result<(), ToolkitError> {
    if media_type.len() > MAX_MEDIA_TYPE {
        return Err(ToolkitError::invalid(format!(
            "Media type is {} bytes; maximum is {MAX_MEDIA_TYPE}",
            media_type.len()
        )));
    }
    let bytes = media_type.as_bytes();
    let bad = |i: usize, what: &str| {
        Err(ToolkitError::invalid(format!(
            "Invalid media type: {what} (found {})",
            describe(media_type, i)
        ))
        .at(i))
    };
    // Expected token positions: type, "/", subtype, then (";", name, "=", value)*.
    let mut i = 0;
    let token = |i: &mut usize, what: &str| -> Result<(), ToolkitError> {
        let start = *i;
        while *i < bytes.len() && is_token(bytes[*i]) {
            *i += 1;
        }
        if *i == start {
            return bad(*i, format!("expected {what}").as_str());
        }
        Ok(())
    };
    token(&mut i, "a type such as \"image\"")?;
    if bytes.get(i) != Some(&b'/') {
        return bad(i, "expected '/' after the type");
    }
    i += 1;
    token(&mut i, "a subtype such as \"png\"")?;
    while i < bytes.len() {
        if bytes[i] != b';' {
            return bad(i, "expected ';' before a parameter");
        }
        i += 1;
        token(&mut i, "a parameter name")?;
        if bytes.get(i) != Some(&b'=') {
            return bad(i, "expected '=' after the parameter name");
        }
        i += 1;
        token(&mut i, "a parameter value")?;
    }
    Ok(())
}

pub fn encode_data_url(input: &[u8], media_type: &str) -> Result<String, ToolkitError> {
    check_input(input.len(), BASE64_MAX_INPUT)?;
    let media_type = if media_type.is_empty() {
        DEFAULT_ENCODE_MEDIA_TYPE
    } else {
        check_media_type(media_type)?;
        media_type
    };
    let prefix = format!("data:{media_type};base64,");
    let len = prefix.len() + encoded_len(input.len(), true, 0);
    check_output(len)?;
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(prefix.as_bytes());
    encode_into(input, EncodeOptions::default(), &mut out);
    ascii_string(out)
}

fn percent_decode(input: &[u8]) -> Vec<u8> {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'%' {
            if let (Some(h), Some(l)) = (
                input.get(i + 1).copied().and_then(hex),
                input.get(i + 2).copied().and_then(hex),
            ) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(input[i]);
        i += 1;
    }
    out
}

pub fn decode_data_url(input: &str) -> Result<DataUrl, ToolkitError> {
    check_input(input.len(), BASE64_MAX_INPUT)?;
    // URL parsing strips leading and trailing C0 controls and spaces.
    let start = input.len() - input.trim_start_matches(|c: char| c <= ' ').len();
    let url = input[start..].trim_end_matches(|c: char| c <= ' ');
    if url.len() < 5 || !url.as_bytes()[..5].eq_ignore_ascii_case(b"data:") {
        return Err(ToolkitError::invalid("Not a data: URL (must start with \"data:\")").at(start));
    }
    let rest = &url[5..];
    let rest = rest.split_once('#').map_or(rest, |(before, _)| before);
    let Some(comma) = rest.find(',') else {
        return Err(ToolkitError::malformed(
            "A data: URL needs a ',' between the media type and the data",
        )
        .at(start + url.len()));
    };
    let body_start = start + 5 + comma + 1;
    let header = rest[..comma].trim_matches(|c: char| c.is_ascii_whitespace());
    let body = &rest[comma + 1..];

    // WHATWG fetch: a header ending in ";" + optional spaces + "base64" (any case).
    let mut media_type = header;
    let mut base64 = false;
    let trimmed = header.trim_end_matches(|c: char| c.is_ascii_whitespace());
    if trimmed.len() >= 6 && trimmed.as_bytes()[trimmed.len() - 6..].eq_ignore_ascii_case(b"base64")
    {
        let before = trimmed[..trimmed.len() - 6].trim_end_matches(' ');
        if let Some(stripped) = before.strip_suffix(';') {
            media_type = stripped.trim_end_matches(|c: char| c.is_ascii_whitespace());
            base64 = true;
        }
    }
    let media_type = if media_type.is_empty() {
        DEFAULT_DATA_MEDIA_TYPE.to_owned()
    } else if media_type.starts_with(';') {
        format!("text/plain{media_type}")
    } else {
        media_type.to_owned()
    };

    let decoded = percent_decode(body.as_bytes());
    let bytes = if base64 {
        let percent_free = !body.contains('%');
        let text = String::from_utf8(decoded).map_err(|e| {
            let err = ToolkitError::malformed("Base64 data contains non-ASCII bytes");
            if percent_free {
                err.at(body_start + e.utf8_error().valid_up_to())
            } else {
                err
            }
        })?;
        let options = DecodeOptions::default();
        decode_impl(&text, options, false)
            .map_err(|mut e| {
                // Offsets map back to the URL only when percent-decoding changed nothing.
                e.offset = match (percent_free, e.offset) {
                    (true, Some(o)) => u32::try_from(body_start + o as usize).ok(),
                    _ => None,
                };
                e
            })?
            .bytes
    } else {
        decoded
    };
    check_output(bytes.len())?;
    Ok(DataUrl {
        media_type,
        base64,
        bytes,
    })
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "base64" });
    use exports::api::{
        Alphabet, DataUrl, DecodeAlphabet, DecodeOptions, DecodeResult, EncodeOptions, Guest,
        PaddingPolicy, ToolkitError,
    };
    toolkit_common::wit_error!(exports::api);

    fn alphabet(a: Alphabet) -> super::Alphabet {
        match a {
            Alphabet::Standard => super::Alphabet::Standard,
            Alphabet::UrlSafe => super::Alphabet::UrlSafe,
        }
    }

    struct Component;
    impl Guest for Component {
        fn encode(input: Vec<u8>, options: EncodeOptions) -> Result<String, ToolkitError> {
            Ok(super::encode(
                &input,
                super::EncodeOptions {
                    alphabet: alphabet(options.alphabet),
                    padding: options.padding,
                    line_length: options.line_length,
                },
            )?)
        }
        fn decode(input: String, options: DecodeOptions) -> Result<DecodeResult, ToolkitError> {
            let d = super::decode(
                &input,
                super::DecodeOptions {
                    alphabet: match options.alphabet {
                        DecodeAlphabet::Standard => super::DecodeAlphabet::Standard,
                        DecodeAlphabet::UrlSafe => super::DecodeAlphabet::UrlSafe,
                        DecodeAlphabet::Any => super::DecodeAlphabet::Any,
                    },
                    padding: match options.padding {
                        PaddingPolicy::Optional => super::Padding::Optional,
                        PaddingPolicy::Required => super::Padding::Required,
                        PaddingPolicy::Forbidden => super::Padding::Forbidden,
                    },
                    ignore_whitespace: options.ignore_whitespace,
                },
            )?;
            Ok(DecodeResult {
                bytes: d.bytes,
                alphabet: match d.alphabet {
                    super::Alphabet::Standard => Alphabet::Standard,
                    super::Alphabet::UrlSafe => Alphabet::UrlSafe,
                },
                padded: d.padded,
                whitespace: d.whitespace,
            })
        }
        fn encode_data_url(input: Vec<u8>, media_type: String) -> Result<String, ToolkitError> {
            Ok(super::encode_data_url(&input, &media_type)?)
        }
        fn decode_data_url(input: String) -> Result<DataUrl, ToolkitError> {
            let d = super::decode_data_url(&input)?;
            Ok(DataUrl {
                media_type: d.media_type,
                base64: d.base64,
                bytes: d.bytes,
            })
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;
    use toolkit_common::ErrorCode;

    fn enc(input: &[u8]) -> String {
        encode(input, EncodeOptions::default()).unwrap()
    }
    fn dec(input: &str) -> Vec<u8> {
        decode(input, DecodeOptions::default()).unwrap().bytes
    }
    fn dec_err(input: &str, options: DecodeOptions) -> (ErrorCode, Option<u32>) {
        let e = decode(input, options).unwrap_err();
        (e.code, e.offset)
    }

    #[test]
    fn rfc4648_vectors() {
        // RFC 4648 section 10.
        for (plain, coded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(enc(plain.as_bytes()), coded);
            assert_eq!(dec(coded), plain.as_bytes());
            assert_eq!(dec(coded.trim_end_matches('=')), plain.as_bytes());
            let unpadded = EncodeOptions {
                padding: false,
                ..Default::default()
            };
            assert_eq!(
                encode(plain.as_bytes(), unpadded).unwrap(),
                coded.trim_end_matches('=')
            );
        }
    }

    #[test]
    fn all_byte_values_round_trip_in_both_alphabets() {
        let all: Vec<u8> = (0..=255).collect();
        for n in 0..all.len() {
            for alphabet in [Alphabet::Standard, Alphabet::UrlSafe] {
                for padding in [true, false] {
                    let o = EncodeOptions {
                        alphabet,
                        padding,
                        line_length: 0,
                    };
                    let s = encode(&all[..n], o).unwrap();
                    assert_eq!(s.len(), encoded_len(n, padding, 0));
                    let d = decode(&s, DecodeOptions::default()).unwrap();
                    assert_eq!(d.bytes, &all[..n]);
                    assert_eq!(d.padded, padding && n % 3 != 0);
                }
            }
        }
        let url = encode(
            &[0xfb, 0xff],
            EncodeOptions {
                alphabet: Alphabet::UrlSafe,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(url, "-_8=");
        assert_eq!(enc(&[0xfb, 0xff]), "+/8=");
        assert_eq!(
            decode("-_8=", DecodeOptions::default()).unwrap().alphabet,
            Alphabet::UrlSafe
        );
        assert_eq!(
            decode("Zg==", DecodeOptions::default()).unwrap().alphabet,
            Alphabet::Standard
        );
    }

    #[test]
    fn line_wrapping() {
        let data = vec![0u8; 100];
        let o = EncodeOptions {
            line_length: 76,
            ..Default::default()
        };
        let s = encode(&data, o).unwrap();
        let lines: Vec<&str> = s.split('\n').collect();
        assert_eq!(lines.iter().map(|l| l.len()).collect::<Vec<_>>(), [76, 60]);
        assert!(!s.ends_with('\n'));
        assert_eq!(s.len(), encoded_len(100, true, 76));
        assert_eq!(dec(&s), data);
        // Exactly one full line: no break.
        assert!(!encode(&[0; 57], o).unwrap().contains('\n'));
        assert_eq!(encode(&[], o).unwrap(), "");
        for bad in [1, 3, 1025] {
            let e = encode(
                b"x",
                EncodeOptions {
                    line_length: bad,
                    ..Default::default()
                },
            )
            .unwrap_err();
            assert_eq!(e.code, ErrorCode::InvalidInput);
        }
        // PEM-style CRLF lines decode too.
        assert_eq!(dec("Zm9v\r\nYmFy\r\n"), b"foobar");
    }

    #[test]
    fn malformed_input_reports_byte_offsets() {
        let d = DecodeOptions::default();
        assert_eq!(dec_err("Zm9v!", d), (ErrorCode::MalformedData, Some(4)));
        // Non-ASCII: offset is a UTF-8 byte offset, message names the code point.
        let e = decode("Zé9v", d).unwrap_err();
        assert_eq!((e.offset, e.message.contains("U+00E9")), (Some(1), true));
        assert_eq!(dec_err("Zm9vY", d), (ErrorCode::MalformedData, Some(4))); // single trailing char
        assert_eq!(dec_err("Zg=", d), (ErrorCode::MalformedData, Some(2))); // too little padding
        assert_eq!(dec_err("Zm8==", d), (ErrorCode::MalformedData, Some(3))); // too much
        assert_eq!(dec_err("Zm9v=", d), (ErrorCode::MalformedData, Some(4)));
        assert_eq!(dec_err("====", d), (ErrorCode::MalformedData, Some(0)));
        assert_eq!(dec_err("Zg==Zg==", d), (ErrorCode::MalformedData, Some(4))); // data after padding
        assert_eq!(dec_err("Zh==", d), (ErrorCode::MalformedData, Some(1))); // non-canonical
        assert_eq!(dec_err("Zm9=", d), (ErrorCode::MalformedData, Some(2)));
        assert_eq!(dec("Zg = =\n"), b"f"); // whitespace inside padding is skipped
    }

    #[test]
    fn options_are_enforced() {
        let strict = DecodeOptions {
            alphabet: DecodeAlphabet::Standard,
            padding: Padding::Required,
            ignore_whitespace: false,
        };
        assert_eq!(decode("Zm9vYg==", strict).unwrap().bytes, b"foob");
        assert_eq!(
            dec_err("Zm9v Yg==", strict),
            (ErrorCode::MalformedData, Some(4))
        );
        assert_eq!(
            dec_err("Zm9vYg", strict),
            (ErrorCode::MalformedData, Some(6))
        );
        assert_eq!(dec_err("-_8=", strict), (ErrorCode::MalformedData, Some(0)));
        let url = DecodeOptions {
            alphabet: DecodeAlphabet::UrlSafe,
            padding: Padding::Forbidden,
            ignore_whitespace: true,
        };
        assert_eq!(decode("-_8", url).unwrap().bytes, [0xfb, 0xff]);
        assert_eq!(dec_err("-_8=", url), (ErrorCode::MalformedData, Some(3)));
        assert_eq!(dec_err("ab+/", url), (ErrorCode::MalformedData, Some(2)));
        // Any: mixing alphabets is rejected at the first conflicting character.
        let e = decode("+_8=", DecodeOptions::default()).unwrap_err();
        assert_eq!(e.offset, Some(1));
        assert!(e.message.contains("standard"), "{}", e.message);
        let d = decode(" Zm9v\n", DecodeOptions::default()).unwrap();
        assert_eq!((d.whitespace, d.padded), (2, false));
    }

    #[test]
    fn data_urls() {
        assert_eq!(
            encode_data_url(b"foo", "text/plain;charset=utf-8").unwrap(),
            "data:text/plain;charset=utf-8;base64,Zm9v"
        );
        assert_eq!(
            encode_data_url(&[], "").unwrap(),
            "data:application/octet-stream;base64,"
        );
        for (bad, offset) in [
            ("text", 4),
            ("text/", 5),
            ("/plain", 0),
            ("text/plain;", 11),
            ("text/plain;charset", 18),
            ("text/plain; charset=x", 11),
            ("text/plain,x", 10),
            ("image/svg+xml;q=\"x\"", 16),
        ] {
            let e = encode_data_url(b"", bad).unwrap_err();
            assert_eq!(
                (e.code, e.offset),
                (ErrorCode::InvalidInput, Some(offset)),
                "{bad}"
            );
        }
        assert!(encode_data_url(b"", "image/svg+xml").is_ok());
        assert!(encode_data_url(b"", &format!("a/{}", "b".repeat(254))).is_err());

        let png = decode_data_url("data:image/png;base64,iVBORw0KGgo=").unwrap();
        assert_eq!(png.media_type, "image/png");
        assert!(png.base64);
        assert_eq!(png.bytes, b"\x89PNG\r\n\x1a\n");
        // Case-insensitive scheme and marker, spaces, fragment, URL-safe and unpadded data.
        let d = decode_data_url("  DATA:image/png ; BASE64 ,iVBO Rw0K-_8#frag\n").unwrap();
        assert_eq!(d.media_type, "image/png");
        assert_eq!(d.bytes, b"\x89PNG\r\n\xfb\xff");
        // Non-canonical trailing bits are accepted here, as browsers do.
        assert_eq!(decode_data_url("data:;base64,Zh==").unwrap().bytes, b"f");
        let text = decode_data_url("data:,Gr%C3%BC%C3%9Fe%2").unwrap();
        assert_eq!(
            (text.media_type.as_str(), text.base64, text.bytes.as_slice()),
            (DEFAULT_DATA_MEDIA_TYPE, false, "Grüße%2".as_bytes())
        );
        assert_eq!(
            decode_data_url("data:;charset=utf-8,x").unwrap().media_type,
            "text/plain;charset=utf-8"
        );
        // A percent-encoded base64 payload works too.
        assert_eq!(decode_data_url("data:;base64,Zm8%3D").unwrap().bytes, b"fo");

        let e = decode_data_url("https://x/a.png").unwrap_err();
        assert_eq!((e.code, e.offset), (ErrorCode::InvalidInput, Some(0)));
        assert_eq!(
            decode_data_url("data:text/plain").unwrap_err().code,
            ErrorCode::MalformedData
        );
        // Offsets point into the original URL.
        let e = decode_data_url(" data:;base64,Zm9v!").unwrap_err();
        assert_eq!((e.code, e.offset), (ErrorCode::MalformedData, Some(18)));
        let e = decode_data_url("data:;base64,Zm%219v").unwrap_err();
        assert_eq!((e.code, e.offset), (ErrorCode::MalformedData, None));
    }

    #[test]
    fn size_limits() {
        let big = vec![0u8; BASE64_MAX_INPUT + 1];
        assert_eq!(enc_err(&big), ErrorCode::LimitExceeded);
        // 48 MiB with the narrowest wrapping would exceed the 64 MiB output cap.
        let max = vec![0u8; BASE64_MAX_INPUT];
        let e = encode(
            &max,
            EncodeOptions {
                line_length: 4,
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(e.code, ErrorCode::LimitExceeded);
        assert_eq!(encoded_len(BASE64_MAX_INPUT, true, 0), 64 * 1024 * 1024);
        let text = "A".repeat(BASE64_MAX_INPUT + 1);
        assert_eq!(
            decode(&text, DecodeOptions::default()).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
        assert_eq!(
            decode_data_url(&text).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
    }

    fn enc_err(input: &[u8]) -> ErrorCode {
        encode(input, EncodeOptions::default()).unwrap_err().code
    }
}
