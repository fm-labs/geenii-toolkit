//! Byte-signature identification, header hints and SHA-256.
//! This is an inspector, not a file validator or antivirus.
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use toolkit_common::{check_input, ToolkitError, INSPECT_MAX_BYTES};

#[derive(Debug, PartialEq, Eq)]
pub struct Detail {
    pub name: String,
    pub value: String,
}
#[derive(Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub bytes: u32,
    pub kind: String,
    pub mime: String,
    pub detection: String,
    pub sha256: String,
    pub header_hex: String,
    pub valid_utf8: bool,
    pub details: Vec<Detail>,
}
fn hex(bytes: &[u8], separated: bool) -> String {
    let mut out = String::new();
    for (i, b) in bytes.iter().enumerate() {
        if separated && i > 0 {
            out.push(' ');
        }
        let _ = write!(out, "{b:02x}");
    }
    out
}
fn add(details: &mut Vec<Detail>, name: &str, value: impl ToString) {
    details.push(Detail {
        name: name.into(),
        value: value.to_string(),
    });
}
fn starts_at(b: &[u8], offset: usize, magic: &[u8]) -> bool {
    b.get(offset..).is_some_and(|tail| tail.starts_with(magic))
}

pub fn inspect(input: &[u8]) -> Result<FileInfo, ToolkitError> {
    check_input(input.len(), INSPECT_MAX_BYTES)?;
    let mut details = Vec::new();
    let utf8 = std::str::from_utf8(input).ok();
    let (kind, mime, detection) = if input.is_empty() {
        ("empty", "application/octet-stream", "empty")
    } else if input.starts_with(b"\x89PNG\r\n\x1a\n") {
        if input.len() >= 24 && starts_at(input, 12, b"IHDR") {
            add(
                &mut details,
                "header-width",
                u32::from_be_bytes(input[16..20].try_into().unwrap()),
            );
            add(
                &mut details,
                "header-height",
                u32::from_be_bytes(input[20..24].try_into().unwrap()),
            );
        }
        ("png", "image/png", "signature")
    } else if input.starts_with(&[0xff, 0xd8, 0xff]) {
        ("jpeg", "image/jpeg", "signature")
    } else if input.starts_with(b"GIF87a") || input.starts_with(b"GIF89a") {
        if input.len() >= 10 {
            add(
                &mut details,
                "header-width",
                u16::from_le_bytes(input[6..8].try_into().unwrap()),
            );
            add(
                &mut details,
                "header-height",
                u16::from_le_bytes(input[8..10].try_into().unwrap()),
            );
        }
        ("gif", "image/gif", "signature")
    } else if input.starts_with(b"RIFF") && starts_at(input, 8, b"WEBP") {
        ("webp", "image/webp", "signature")
    } else if input.starts_with(b"RIFF") && starts_at(input, 8, b"WAVE") {
        ("wav", "audio/wav", "signature")
    } else if input.starts_with(b"fLaC") {
        ("flac", "audio/flac", "signature")
    } else if input.starts_with(b"OggS") {
        ("ogg", "application/ogg", "signature")
    } else if input.starts_with(b"%PDF-") {
        ("pdf", "application/pdf", "signature")
    } else if input.starts_with(b"PK\x03\x04")
        || input.starts_with(b"PK\x05\x06")
        || input.starts_with(b"PK\x07\x08")
    {
        ("zip", "application/zip", "signature")
    } else if input.starts_with(&[0x1f, 0x8b]) {
        ("gzip", "application/gzip", "signature")
    } else if input.starts_with(b"\x7fELF") {
        if let Some(class) = input.get(4) {
            add(
                &mut details,
                "elf-class",
                match class {
                    1 => "32-bit",
                    2 => "64-bit",
                    _ => "unknown",
                },
            );
        }
        ("elf", "application/x-elf", "signature")
    } else if input.starts_with(b"\0asm") {
        if let Some(version) = input.get(4..8) {
            add(&mut details, "version-bytes", hex(version, true));
        }
        if starts_at(input, 4, &[0x0d, 0, 1, 0]) {
            ("wasm-component", "application/wasm", "signature")
        } else {
            ("wasm", "application/wasm", "signature")
        }
    } else if starts_at(input, 4, b"ftyp") && input.len() >= 12 {
        add(
            &mut details,
            "major-brand",
            String::from_utf8_lossy(&input[8..12]),
        );
        ("iso-bmff", "application/octet-stream", "signature")
    } else if let Some(s) = utf8.filter(|s| {
        s.chars()
            .all(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n'))
    }) {
        // Only attempt JSON parsing for smaller files; no archive or document expansion.
        if s.len() <= 4 * 1024 * 1024
            && serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).is_ok()
        {
            ("json", "application/json", "parsed")
        } else {
            ("text", "text/plain", "heuristic")
        }
    } else {
        ("unknown", "application/octet-stream", "unknown")
    };
    Ok(FileInfo {
        bytes: input.len() as u32,
        kind: kind.into(),
        mime: mime.into(),
        detection: detection.into(),
        sha256: hex(&Sha256::digest(input), false),
        header_hex: hex(&input[..input.len().min(32)], true),
        valid_utf8: utf8.is_some(),
        details,
    })
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "inspect" });
    use exports::api::{Detail, FileInfo, Guest, ToolkitError};
    toolkit_common::wit_error!(exports::api);
    struct Component;
    impl Guest for Component {
        fn file(input: Vec<u8>) -> Result<FileInfo, ToolkitError> {
            let i = super::inspect(&input)?;
            Ok(FileInfo {
                bytes: i.bytes,
                kind: i.kind,
                mime: i.mime,
                detection: i.detection,
                sha256: i.sha256,
                header_hex: i.header_hex,
                valid_utf8: i.valid_utf8,
                details: i
                    .details
                    .into_iter()
                    .map(|d| Detail {
                        name: d.name,
                        value: d.value,
                    })
                    .collect(),
            })
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sha_and_text() {
        let i = inspect(b"abc").unwrap();
        assert_eq!(
            i.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(i.kind, "text");
        assert_eq!(i.header_hex, "61 62 63");
    }
    #[test]
    fn signatures_and_short_input() {
        assert_eq!(inspect(b"PK\x03\x04").unwrap().kind, "zip");
        assert_eq!(inspect(b"\x89PNG\r\n\x1a\n").unwrap().kind, "png");
        assert!(inspect(b"\x89PNG\r\n\x1a\n").unwrap().details.is_empty());
        assert_eq!(
            inspect(b"\0asm\x0d\0\x01\0").unwrap().kind,
            "wasm-component"
        );
        assert_eq!(inspect(&[0xff, 0]).unwrap().kind, "unknown");
        assert_eq!(inspect(b"").unwrap().kind, "empty");
        assert_eq!(inspect(br#"{"a":1}"#).unwrap().kind, "json");
    }
}
