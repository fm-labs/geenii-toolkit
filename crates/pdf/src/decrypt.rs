//! Removing password protection (standard security handler: RC4 40/128-bit, AES-128,
//! AES-256). The document is opened with the user or the owner password (or none, when the
//! user password is empty) and written back without encryption, so every permission
//! restriction goes with it, as with `qpdf --decrypt`.
use lopdf::encryption::{EncryptionState, Permissions};
use lopdf::{Dictionary, Document, Object};
use toolkit_common::{ToolkitError, PDF_MAX_OUTPUT};

use crate::encrypt::Allow;

/// How the document was protected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Method {
    Aes256,
    Aes128,
    /// RC4 with this key length in bits (40 to 128).
    Rc4(u32),
}

/// Which password opened the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenedWith {
    /// The user password is empty: anyone could open the file.
    NoPassword,
    UserPassword,
    OwnerPassword,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decrypted {
    pub bytes: Vec<u8>,
    pub method: Method,
    pub opened_with: OpenedWith,
    /// What the file allowed user-password readers to do (lifted in `bytes`).
    pub permissions: Allow,
}

/// Returns `input` without encryption. `password` may be the user or the owner password; an
/// empty one opens files whose user password is empty. A wrong (non-empty) password is
/// `invalid-input` even when the file would open without one.
pub fn decrypt(input: &[u8], password: &str) -> Result<Decrypted, ToolkitError> {
    // lopdf's revision 3/4 password check computes a /U value whose last 16 bytes are random
    // filler; only the first 16 are compared and nothing random ends up in the output. The
    // wasm build's getrandom backend is the caller-seeded generator, so seed it with a
    // constant instead of failing (native builds use the operating system's generator).
    let _seeded = crate::encrypt::entropy::seed(b"toolkit-pdf decrypt: comparison filler only");
    let mut doc = super::parse(input, Some(password))?;
    let Some(state) = doc.encryption_state.take() else {
        return Err(if doc.trailer.has(b"Encrypt") {
            // lopdf leaves the objects unread when neither the empty nor the given password fit.
            ToolkitError::new(
                toolkit_common::ErrorCode::Encrypted,
                "The PDF needs a password to open",
            )
        } else {
            ToolkitError::invalid("The PDF is not encrypted")
        });
    };

    let opened_with = opened_with(&state, doc.trailer.get(b"ID").ok(), password)?;
    let method = method(&state);
    let permissions = allow(state.permissions());

    // The cross-reference and object streams of the input are rebuilt or dropped when saving,
    // and a linearization dictionary no longer matches the file; leave them out.
    doc.objects.retain(|_, o| {
        !matches!(o.type_name(), Ok(t) if t == b"ObjStm" || t == b"XRef" || t == b"Linearized")
    });
    // A fresh trailer with what a plain file needs; the file identifier stays (same document).
    let mut trailer = Dictionary::new();
    for key in [&b"Root"[..], b"Info", b"ID"] {
        if let Ok(value) = doc.trailer.get(key) {
            trailer.set(key, value.clone());
        }
    }
    if !trailer.has(b"Root") {
        return Err(ToolkitError::malformed("The PDF has no document catalog"));
    }
    doc.trailer = trailer;

    let mut bytes = Vec::new();
    doc.save_to(&mut bytes)
        .map_err(|e| ToolkitError::internal(format!("Cannot write the PDF: {e}")))?;
    if bytes.len() > PDF_MAX_OUTPUT {
        return Err(ToolkitError::limit(format!(
            "The decrypted PDF would be larger than {PDF_MAX_OUTPUT} bytes"
        )));
    }
    Ok(Decrypted {
        bytes,
        method,
        opened_with,
        permissions,
    })
}

/// Checks `password` against the encryption dictionary rebuilt from `state` (lopdf removes
/// the original while decrypting, and opens files with an empty user password whatever
/// password it was given).
fn opened_with(
    state: &EncryptionState,
    id: Option<&Object>,
    password: &str,
) -> Result<OpenedWith, ToolkitError> {
    let dict = state
        .encode()
        .map_err(|e| ToolkitError::internal(format!("Cannot check the password: {e}")))?;
    let mut probe = Document::new();
    let dict_id = probe.add_object(dict);
    probe.trailer.set("Encrypt", Object::Reference(dict_id));
    if let Some(id) = id {
        probe.trailer.set("ID", id.clone());
    }
    if probe.authenticate_owner_password(password).is_ok() {
        Ok(OpenedWith::OwnerPassword)
    } else if probe.authenticate_user_password(password).is_ok() {
        Ok(if password.is_empty() {
            OpenedWith::NoPassword
        } else {
            OpenedWith::UserPassword
        })
    } else {
        Err(ToolkitError::invalid("The password is incorrect"))
    }
}

fn method(state: &EncryptionState) -> Method {
    if state.version() >= 5 {
        return Method::Aes256;
    }
    let stream = state.get_stream_filter();
    let filter = if stream.method() == b"Identity" {
        state.get_string_filter()
    } else {
        stream
    };
    match filter.method() {
        b"AESV3" => Method::Aes256,
        b"AESV2" => Method::Aes128,
        // V1 is always 40-bit; V2 and V4 RC4 take /Length (40 when absent).
        _ => Method::Rc4(match (state.version(), state.key_length()) {
            (1, _) => 40,
            (4, _) => 128,
            (_, Some(bits)) => bits as u32,
            (_, None) => 40,
        }),
    }
}

fn allow(p: Permissions) -> Allow {
    Allow {
        print: p.contains(Permissions::PRINTABLE),
        print_high_quality: p.contains(Permissions::PRINTABLE_IN_HIGH_QUALITY),
        modify: p.contains(Permissions::MODIFIABLE),
        copy: p.contains(Permissions::COPYABLE),
        annotate: p.contains(Permissions::ANNOTABLE),
        fill_forms: p.contains(Permissions::FILLABLE),
        accessibility: p.contains(Permissions::COPYABLE_FOR_ACCESSIBILITY),
        assemble: p.contains(Permissions::ASSEMBLABLE),
    }
}
