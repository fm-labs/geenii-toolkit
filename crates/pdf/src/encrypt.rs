//! Password protection with the standard security handler: AES-256 (revision 6, PDF 2.0) or
//! AES-128 (revision 4, PDF 1.6). RC4 is not offered.
//!
//! Encryption needs random bytes (file encryption key, salts, AES IVs, file identifier). The
//! component has no access to host randomness, so the caller passes entropy; it seeds a
//! SHA-256 based generator ([`entropy`]) that also serves as getrandom's custom backend in the
//! wasm build, which is where lopdf takes its salts and IVs from. Native builds (CLI host
//! tests) let lopdf use the operating system's generator for those.
use std::collections::BTreeMap;
use std::sync::Arc;

use lopdf::encryption::crypt_filters::{Aes128CryptFilter, Aes256CryptFilter, CryptFilter};
use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
use lopdf::{Dictionary, Object, StringFormat};
use toolkit_common::{ToolkitError, PDF_MAX_OUTPUT};

/// Minimum and maximum entropy accepted by [`encrypt`].
pub const ENTROPY_MIN: usize = 32;
pub const ENTROPY_MAX: usize = 1024;
/// AES-256 passwords: UTF-8 bytes used by the key derivation (ISO 32000-2, 7.6.4.3.3).
pub const AES256_MAX_PASSWORD: usize = 127;
/// AES-128 passwords: PDFDocEncoding bytes used by the key derivation (ISO 32000-2, 7.6.4.3.2).
pub const AES128_MAX_PASSWORD: usize = 32;

/// Encryption algorithm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cipher {
    /// AES-256 (security handler revision 6, PDF 2.0). Recommended.
    Aes256,
    /// AES-128 (revision 4, PDF 1.6), for older readers.
    Aes128,
}

/// What a reader may do when the document is opened with the user password. The owner
/// password always grants everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allow {
    pub print: bool,
    pub print_high_quality: bool,
    pub modify: bool,
    pub copy: bool,
    pub annotate: bool,
    pub fill_forms: bool,
    pub accessibility: bool,
    pub assemble: bool,
}

impl Allow {
    pub const ALL: Allow = Allow {
        print: true,
        print_high_quality: true,
        modify: true,
        copy: true,
        annotate: true,
        fill_forms: true,
        accessibility: true,
        assemble: true,
    };

    fn bits(self) -> Permissions {
        let mut p = Permissions::empty();
        for (on, flag) in [
            (self.print, Permissions::PRINTABLE),
            (
                self.print_high_quality,
                Permissions::PRINTABLE_IN_HIGH_QUALITY,
            ),
            (self.modify, Permissions::MODIFIABLE),
            (self.copy, Permissions::COPYABLE),
            (self.annotate, Permissions::ANNOTABLE),
            (self.fill_forms, Permissions::FILLABLE),
            (self.accessibility, Permissions::COPYABLE_FOR_ACCESSIBILITY),
            (self.assemble, Permissions::ASSEMBLABLE),
        ] {
            if on {
                p |= flag;
            }
        }
        p
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EncryptOptions<'a> {
    /// Needed to open the document; empty opens it without a password (the permissions
    /// still apply).
    pub user_password: &'a str,
    /// Grants every permission; empty means the same as the user password.
    pub owner_password: &'a str,
    pub cipher: Cipher,
    pub allow: Allow,
}

fn check_password(which: &str, password: &str, cipher: Cipher) -> Result<(), ToolkitError> {
    match cipher {
        Cipher::Aes256 if password.len() > AES256_MAX_PASSWORD => Err(ToolkitError::invalid(
            format!("The {which} password is longer than {AES256_MAX_PASSWORD} bytes (UTF-8)"),
        )),
        Cipher::Aes128 => {
            // PDFDocEncoding agrees with Latin-1 on these; other characters cannot be typed
            // identically in every reader.
            if let Some(c) = password
                .chars()
                .find(|&c| !matches!(c, ' '..='~' | '\u{A1}'..='\u{FF}'))
            {
                return Err(ToolkitError::invalid(format!(
                    "The {which} password contains {c:?}; AES-128 passwords may only use printable Latin-1 characters (use AES-256)"
                )));
            }
            if password.chars().count() > AES128_MAX_PASSWORD {
                return Err(ToolkitError::invalid(format!(
                    "The {which} password is longer than {AES128_MAX_PASSWORD} characters; AES-128 would ignore the rest (use AES-256)"
                )));
            }
            Ok(())
        }
        Cipher::Aes256 => Ok(()),
    }
}

/// Returns `input` encrypted with `options`. `entropy` (32 to 1024 bytes) must come from a
/// cryptographically secure source; it is the only source of randomness in the wasm build.
pub fn encrypt(
    input: &[u8],
    options: &EncryptOptions,
    entropy: &[u8],
) -> Result<Vec<u8>, ToolkitError> {
    if !(ENTROPY_MIN..=ENTROPY_MAX).contains(&entropy.len()) {
        return Err(ToolkitError::invalid(format!(
            "Entropy must be {ENTROPY_MIN} to {ENTROPY_MAX} random bytes; got {}",
            entropy.len()
        )));
    }
    if options.user_password.is_empty() && options.owner_password.is_empty() {
        return Err(ToolkitError::invalid(
            "Set a user password, an owner password, or both",
        ));
    }
    check_password("user", options.user_password, options.cipher)?;
    check_password("owner", options.owner_password, options.cipher)?;
    let owner = if options.owner_password.is_empty() {
        options.user_password
    } else {
        options.owner_password
    };

    let mut doc = super::load(input)?;
    let _seeded = entropy::seed(entropy);

    // Object and cross-reference streams and the linearization dictionary are rebuilt or
    // dropped when saving; leave them out instead of encrypting them.
    doc.objects.retain(|_, o| {
        !matches!(o.type_name(), Ok(t) if t == b"ObjStm" || t == b"XRef" || t == b"Linearized")
    });
    // A fresh trailer: the catalog, the document info and a file identifier (needed by the
    // AES-128 key derivation; a new one, since this is a new file).
    let root = doc
        .trailer
        .get(b"Root")
        .map_err(|_| ToolkitError::malformed("The PDF has no document catalog"))?
        .clone();
    let mut trailer = Dictionary::new();
    trailer.set("Root", root.clone());
    if let Ok(info) = doc.trailer.get(b"Info") {
        trailer.set("Info", info.clone());
    }
    let id = entropy::bytes::<16>();
    let id = Object::String(id.to_vec(), StringFormat::Hexadecimal);
    trailer.set("ID", vec![id.clone(), id]);
    doc.trailer = trailer;

    // Minimum versions: AES-128 is PDF 1.6; AES-256 is PDF 2.0, or 1.7 with Adobe extension
    // level 8 (what most readers expect from a 1.x file).
    let minimum = match options.cipher {
        Cipher::Aes128 => "1.6",
        Cipher::Aes256 => "1.7",
    };
    if doc.version.as_str() < minimum {
        doc.version = minimum.into();
    }
    if options.cipher == Cipher::Aes256 && doc.version.as_str() < "2.0" {
        let catalog = match root {
            Object::Reference(id) => doc.get_dictionary_mut(id).ok(),
            _ => None,
        }
        .ok_or_else(|| ToolkitError::malformed("The PDF has no document catalog"))?;
        let mut extensions = match catalog.get(b"Extensions") {
            Ok(Object::Dictionary(d)) => d.clone(),
            _ => Dictionary::new(),
        };
        extensions.set(
            "ADBE",
            Dictionary::from_iter([
                ("BaseVersion", Object::Name(b"1.7".to_vec())),
                ("ExtensionLevel", Object::Integer(8)),
            ]),
        );
        catalog.set("Extensions", extensions);
    }

    let filters = |f: Arc<dyn CryptFilter>| BTreeMap::from([(b"StdCF".to_vec(), f)]);
    let file_key = entropy::bytes::<32>();
    let version = match options.cipher {
        Cipher::Aes256 => EncryptionVersion::V5 {
            encrypt_metadata: true,
            crypt_filters: filters(Arc::new(Aes256CryptFilter)),
            file_encryption_key: &file_key,
            stream_filter: b"StdCF".to_vec(),
            string_filter: b"StdCF".to_vec(),
            owner_password: owner,
            user_password: options.user_password,
            permissions: options.allow.bits(),
        },
        Cipher::Aes128 => EncryptionVersion::V4 {
            document: &doc,
            encrypt_metadata: true,
            crypt_filters: filters(Arc::new(Aes128CryptFilter)),
            stream_filter: b"StdCF".to_vec(),
            string_filter: b"StdCF".to_vec(),
            owner_password: owner,
            user_password: options.user_password,
            permissions: options.allow.bits(),
        },
    };
    let state = EncryptionState::try_from(version)
        .map_err(|e| ToolkitError::invalid(format!("The password cannot be used: {e}")))?;
    doc.encrypt(&state)
        .map_err(|e| ToolkitError::internal(format!("Cannot encrypt the PDF: {e}")))?;
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes)
        .map_err(|e| ToolkitError::internal(format!("Cannot write the PDF: {e}")))?;
    if bytes.len() > PDF_MAX_OUTPUT {
        return Err(ToolkitError::limit(format!(
            "The encrypted PDF would be larger than {PDF_MAX_OUTPUT} bytes"
        )));
    }
    Ok(bytes)
}

/// A deterministic random bit generator seeded from caller entropy: block `n` is
/// SHA-256(domain ‖ key ‖ n), with key = SHA-256(domain ‖ entropy). Only used while
/// [`seed`]'s guard is alive.
pub(crate) mod entropy {
    use sha2::{Digest, Sha256};
    use std::cell::RefCell;

    const DOMAIN: &[u8] = b"toolkit-pdf entropy v1\0";

    struct Generator {
        key: [u8; 32],
        counter: u64,
    }

    thread_local! {
        static GENERATOR: RefCell<Option<Generator>> = const { RefCell::new(None) };
    }

    pub struct Seeded(());

    impl Drop for Seeded {
        fn drop(&mut self) {
            GENERATOR.with(|g| *g.borrow_mut() = None);
        }
    }

    /// Seeds the generator until the returned guard is dropped.
    pub fn seed(entropy: &[u8]) -> Seeded {
        let key: [u8; 32] = Sha256::new()
            .chain_update(DOMAIN)
            .chain_update(entropy)
            .finalize()
            .into();
        GENERATOR.with(|g| *g.borrow_mut() = Some(Generator { key, counter: 0 }));
        Seeded(())
    }

    /// Fills `dest`; false if the generator is not seeded.
    pub fn fill(dest: &mut [u8]) -> bool {
        GENERATOR.with(|g| {
            let mut g = g.borrow_mut();
            let Some(g) = g.as_mut() else {
                return false;
            };
            for chunk in dest.chunks_mut(32) {
                let block = Sha256::new()
                    .chain_update(DOMAIN)
                    .chain_update(g.key)
                    .chain_update(g.counter.to_le_bytes())
                    .finalize();
                g.counter += 1;
                chunk.copy_from_slice(&block[..chunk.len()]);
            }
            true
        })
    }

    /// `N` bytes from the seeded generator. Panics if it is not seeded (a bug).
    pub fn bytes<const N: usize>() -> [u8; N] {
        let mut out = [0u8; N];
        assert!(fill(&mut out), "entropy generator used before seeding");
        out
    }

    /// getrandom's custom backend (build flag `getrandom_backend="custom"`): lopdf takes its
    /// salts and IVs from here. Defined once, in this root crate of the pdf component.
    #[cfg(target_arch = "wasm32")]
    #[no_mangle]
    unsafe extern "Rust" fn __getrandom_v03_custom(
        dest: *mut u8,
        len: usize,
    ) -> Result<(), getrandom::Error> {
        // SAFETY: getrandom passes a writable buffer of `len` bytes, possibly uninitialized;
        // it is zeroed before a slice is formed over it.
        let buf = unsafe {
            core::ptr::write_bytes(dest, 0, len);
            core::slice::from_raw_parts_mut(dest, len)
        };
        if fill(buf) {
            Ok(())
        } else {
            Err(getrandom::Error::UNSUPPORTED)
        }
    }
}
