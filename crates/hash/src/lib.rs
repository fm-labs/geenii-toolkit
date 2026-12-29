//! Cryptographic digests (SHA-256, SHA-512, BLAKE3) of a byte buffer and
//! verification against an expected hex digest.
//!
//! An unkeyed hash shows that two byte sequences are (almost certainly) equal. It is
//! not encryption and, on its own, not proof of who produced a file.
use sha2::{Digest as _, Sha256, Sha512};
use toolkit_common::{check_input, to_hex, ToolkitError, HASH_MAX_BYTES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Sha256,
    Sha512,
    Blake3,
}

impl Algorithm {
    pub const ALL: [Algorithm; 3] = [Algorithm::Sha256, Algorithm::Sha512, Algorithm::Blake3];
    /// Digest length in bytes.
    pub fn digest_len(self) -> usize {
        match self {
            Self::Sha256 | Self::Blake3 => 32,
            Self::Sha512 => 64,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Sha256 => "sha256",
            Self::Sha512 => "sha512",
            Self::Blake3 => "blake3",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Digest {
    pub algorithm: Algorithm,
    pub bytes: Vec<u8>,
    pub hex: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verification {
    pub algorithm: Algorithm,
    pub matches: bool,
    /// The expected digest, normalized to lowercase.
    pub expected_hex: String,
    pub actual_hex: String,
}

enum Hasher {
    Sha256(Sha256),
    Sha512(Sha512),
    Blake3(Box<blake3::Hasher>),
}

impl Hasher {
    fn new(algorithm: Algorithm) -> Self {
        match algorithm {
            Algorithm::Sha256 => Self::Sha256(Sha256::new()),
            Algorithm::Sha512 => Self::Sha512(Sha512::new()),
            Algorithm::Blake3 => Self::Blake3(Box::new(blake3::Hasher::new())),
        }
    }
    fn update(&mut self, data: &[u8]) {
        match self {
            Self::Sha256(h) => h.update(data),
            Self::Sha512(h) => h.update(data),
            Self::Blake3(h) => {
                h.update(data);
            }
        }
    }
    fn finish(self) -> Vec<u8> {
        match self {
            Self::Sha256(h) => h.finalize().to_vec(),
            Self::Sha512(h) => h.finalize().to_vec(),
            Self::Blake3(h) => h.finalize().as_bytes().to_vec(),
        }
    }
}

/// Chunk size for multi-digest passes: each chunk stays in cache while every hasher reads it.
const CHUNK: usize = 64 * 1024;

pub fn digest(input: &[u8], algorithm: Algorithm) -> Result<Digest, ToolkitError> {
    Ok(digest_many(input, &[algorithm])?.remove(0))
}

/// Several digests in one pass over the input. 1..=3 distinct algorithms; the
/// results keep the requested order.
pub fn digest_many(input: &[u8], algorithms: &[Algorithm]) -> Result<Vec<Digest>, ToolkitError> {
    check_input(input.len(), HASH_MAX_BYTES)?;
    if algorithms.is_empty() {
        return Err(ToolkitError::invalid("Choose at least one algorithm"));
    }
    for (i, a) in algorithms.iter().enumerate() {
        if algorithms[..i].contains(a) {
            return Err(ToolkitError::invalid(format!(
                "Algorithm {} is listed twice",
                a.name()
            )));
        }
    }
    let mut hashers: Vec<Hasher> = algorithms.iter().map(|&a| Hasher::new(a)).collect();
    for chunk in input.chunks(CHUNK) {
        for h in &mut hashers {
            h.update(chunk);
        }
    }
    Ok(algorithms
        .iter()
        .zip(hashers)
        .map(|(&algorithm, h)| {
            let bytes = h.finish();
            let hex = to_hex(&bytes);
            Digest {
                algorithm,
                bytes,
                hex,
            }
        })
        .collect())
}

/// Strict hex parsing of an expected digest: exactly `2 × digest length` hex
/// digits, either case, nothing else (no prefix, spaces, separators or newline).
/// On error, `offset` is the index of the first offending character.
pub fn parse_expected(expected: &str, algorithm: Algorithm) -> Result<Vec<u8>, ToolkitError> {
    let want = algorithm.digest_len() * 2;
    if let Some((i, c)) = expected
        .char_indices()
        .find(|(_, c)| !c.is_ascii_hexdigit())
    {
        return Err(ToolkitError::invalid(format!(
            "Expected digest may contain only hexadecimal digits; found {c:?}"
        ))
        .at(i));
    }
    if expected.len() != want {
        return Err(ToolkitError::invalid(format!(
            "A {} digest has {want} hex digits; got {}",
            algorithm.name(),
            expected.len()
        )));
    }
    let digits = expected.as_bytes();
    let value = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
    Ok(digits
        .chunks(2)
        .map(|p| value(p[0]) << 4 | value(p[1]))
        .collect())
}

pub fn verify(
    input: &[u8],
    algorithm: Algorithm,
    expected_hex: &str,
) -> Result<Verification, ToolkitError> {
    // Validate the expectation before hashing up to 64 MiB.
    let expected = parse_expected(expected_hex, algorithm)?;
    let actual = digest(input, algorithm)?;
    Ok(Verification {
        algorithm,
        matches: actual.bytes == expected,
        expected_hex: to_hex(&expected),
        actual_hex: actual.hex,
    })
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "hash" });
    use exports::api::{Algorithm, DigestResult, Guest, ToolkitError, VerifyResult};
    toolkit_common::wit_error!(exports::api);

    fn to_native(a: Algorithm) -> super::Algorithm {
        match a {
            Algorithm::Sha256 => super::Algorithm::Sha256,
            Algorithm::Sha512 => super::Algorithm::Sha512,
            Algorithm::Blake3 => super::Algorithm::Blake3,
        }
    }
    fn to_wit(a: super::Algorithm) -> Algorithm {
        match a {
            super::Algorithm::Sha256 => Algorithm::Sha256,
            super::Algorithm::Sha512 => Algorithm::Sha512,
            super::Algorithm::Blake3 => Algorithm::Blake3,
        }
    }
    fn result(d: super::Digest) -> DigestResult {
        DigestResult {
            algorithm: to_wit(d.algorithm),
            digest: d.bytes,
            hex: d.hex,
        }
    }

    struct Component;
    impl Guest for Component {
        fn digest(input: Vec<u8>, algorithm: Algorithm) -> Result<DigestResult, ToolkitError> {
            Ok(result(super::digest(&input, to_native(algorithm))?))
        }
        fn digest_many(
            input: Vec<u8>,
            algorithms: Vec<Algorithm>,
        ) -> Result<Vec<DigestResult>, ToolkitError> {
            let algorithms: Vec<_> = algorithms.into_iter().map(to_native).collect();
            Ok(super::digest_many(&input, &algorithms)?
                .into_iter()
                .map(result)
                .collect())
        }
        fn verify(
            input: Vec<u8>,
            algorithm: Algorithm,
            expected_hex: String,
        ) -> Result<VerifyResult, ToolkitError> {
            let v = super::verify(&input, to_native(algorithm), &expected_hex)?;
            Ok(VerifyResult {
                algorithm: to_wit(v.algorithm),
                matches: v.matches,
                expected_hex: v.expected_hex,
                actual_hex: v.actual_hex,
            })
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;
    use toolkit_common::ErrorCode;

    // Published test vectors: FIPS 180-4 examples (SHA-2) and the BLAKE3 spec/reference.
    const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const EMPTY_SHA512: &str = "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e";
    const ABC_SHA512: &str = "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f";
    const EMPTY_BLAKE3: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";
    const ABC_BLAKE3: &str = "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85";
    // FIPS 180-4: one million 'a'.
    const MILLION_A_SHA256: &str =
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0";

    #[test]
    fn known_vectors() {
        for (input, alg, hex) in [
            (&b""[..], Algorithm::Sha256, EMPTY_SHA256),
            (b"abc", Algorithm::Sha256, ABC_SHA256),
            (b"", Algorithm::Sha512, EMPTY_SHA512),
            (b"abc", Algorithm::Sha512, ABC_SHA512),
            (b"", Algorithm::Blake3, EMPTY_BLAKE3),
            (b"abc", Algorithm::Blake3, ABC_BLAKE3),
        ] {
            let d = digest(input, alg).unwrap();
            assert_eq!(d.hex, hex, "{alg:?} of {input:?}");
            assert_eq!(to_hex(&d.bytes), d.hex);
            assert_eq!(d.bytes.len(), alg.digest_len());
        }
        let million = vec![b'a'; 1_000_000];
        assert_eq!(
            digest(&million, Algorithm::Sha256).unwrap().hex,
            MILLION_A_SHA256
        );
    }

    #[test]
    fn many_in_one_pass_matches_single_and_keeps_order() {
        // Larger than one chunk so chunk boundaries are exercised.
        let input: Vec<u8> = (0..(3 * CHUNK + 17))
            .map(|i| (i * 31 % 251) as u8)
            .collect();
        let order = [Algorithm::Blake3, Algorithm::Sha256, Algorithm::Sha512];
        let many = digest_many(&input, &order).unwrap();
        assert_eq!(many.iter().map(|d| d.algorithm).collect::<Vec<_>>(), order);
        for d in many {
            assert_eq!(d, digest(&input, d.algorithm).unwrap());
        }
        assert_eq!(
            digest_many(b"", &[]).unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            digest_many(b"", &[Algorithm::Sha256, Algorithm::Sha256])
                .unwrap_err()
                .code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn verify_and_strict_hex() {
        let ok = verify(b"abc", Algorithm::Sha256, &ABC_SHA256.to_uppercase()).unwrap();
        assert!(ok.matches);
        assert_eq!(ok.expected_hex, ABC_SHA256);
        let bad = verify(b"abd", Algorithm::Sha256, ABC_SHA256).unwrap();
        assert!(!bad.matches);
        assert_ne!(bad.actual_hex, bad.expected_hex);
        // Right digits, wrong algorithm length.
        assert_eq!(
            verify(b"abc", Algorithm::Sha512, ABC_SHA256)
                .unwrap_err()
                .code,
            ErrorCode::InvalidInput
        );
        // Non-hex characters report their position.
        let e = verify(
            b"abc",
            Algorithm::Sha256,
            &format!("{} ", &ABC_SHA256[..63]),
        )
        .unwrap_err();
        assert_eq!((e.code, e.offset), (ErrorCode::InvalidInput, Some(63)));
        let e = parse_expected(&format!("0x{}", &ABC_SHA256[2..]), Algorithm::Sha256).unwrap_err();
        assert_eq!(e.offset, Some(1));
        assert!(parse_expected("", Algorithm::Blake3).is_err());
        assert!(parse_expected(&format!("{ABC_SHA256}\n"), Algorithm::Sha256).is_err());
        // Multi-byte characters: offset is a byte index.
        assert_eq!(
            parse_expected("é", Algorithm::Sha256).unwrap_err().offset,
            Some(0)
        );
    }

    #[test]
    fn size_limit() {
        let big = vec![0u8; HASH_MAX_BYTES + 1];
        assert_eq!(
            digest(&big, Algorithm::Blake3).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
        assert!(digest(&big[..HASH_MAX_BYTES], Algorithm::Blake3).is_ok());
    }
}
