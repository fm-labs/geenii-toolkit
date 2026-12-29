//! Shared resource policy; no host I/O or runtime dependencies.
pub const TEXT_MAX_BYTES: usize = 4 * 1024 * 1024;
pub const INSPECT_MAX_BYTES: usize = 64 * 1024 * 1024;
pub const IMAGE_MAX_BYTES: usize = 32 * 1024 * 1024;
pub const IMAGE_MAX_OUTPUT: usize = 64 * 1024 * 1024;
pub const IMAGE_MAX_EDGE: u32 = 8192;
pub const IMAGE_MAX_PIXELS: u64 = 16_000_000;
pub const TOP_MAX: u32 = 100;
pub const HASH_MAX_BYTES: usize = 64 * 1024 * 1024;
pub const ENCODING_MAX_INPUT: usize = 16 * 1024 * 1024;
pub const ENCODING_MAX_OUTPUT: usize = 32 * 1024 * 1024;
pub const REGEX_MAX_INPUT: usize = 4 * 1024 * 1024;
pub const REGEX_MAX_PATTERN: usize = 8 * 1024;
pub const REGEX_MAX_REPLACEMENT: usize = 64 * 1024;
pub const REGEX_MAX_MATCHES: u32 = 10_000;
pub const REGEX_MAX_GROUPS: usize = 64;
/// Compiled program size (regex `size_limit`) and lazy-DFA cache (`dfa_size_limit`).
pub const REGEX_PROGRAM_LIMIT: usize = 2 * 1024 * 1024;
pub const REGEX_DFA_LIMIT: usize = 4 * 1024 * 1024;
/// Matched/captured text returned by find, and the text produced by replace.
pub const REGEX_MAX_OUTPUT: usize = 16 * 1024 * 1024;
pub const MARKDOWN_MAX_INPUT: usize = 4 * 1024 * 1024;
pub const MARKDOWN_MAX_OUTPUT: usize = 16 * 1024 * 1024;
/// Headings, links and code blocks listed by analyze (each).
pub const MARKDOWN_MAX_ITEMS: usize = 2_000;
/// Base64 input (bytes to encode, or text to decode) and produced output.
pub const BASE64_MAX_INPUT: usize = 48 * 1024 * 1024;
pub const BASE64_MAX_OUTPUT: usize = 64 * 1024 * 1024;
/// CSV input (UTF-8 text) and produced output (JSON text or CSV bytes).
pub const CSV_MAX_INPUT: usize = 16 * 1024 * 1024;
pub const CSV_MAX_OUTPUT: usize = 64 * 1024 * 1024;
/// Data records (the header record does not count).
pub const CSV_MAX_ROWS: usize = 1_000_000;
/// Fields in any one record.
pub const CSV_MAX_COLUMNS: usize = 10_000;
/// Rows returned by one preview call.
pub const CSV_MAX_PREVIEW: u32 = 500;
/// QR text (UTF-8 bytes). A version-40 symbol holds at most 2,953 bytes, so this only
/// bounds the work before `limit-exceeded`.
pub const QR_MAX_INPUT: usize = 4096;
/// Pixels per module (SVG and PNG).
pub const QR_MAX_SCALE: u32 = 64;
/// Light modules on each side.
pub const QR_MAX_QUIET_ZONE: u32 = 16;
/// PNG edge in pixels (quiet zone included).
pub const QR_MAX_EDGE: u32 = 4096;
pub const PDF_MAX_INPUT: usize = 16 * 1024 * 1024;
/// All parts produced by one split, together.
pub const PDF_MAX_OUTPUT: usize = 64 * 1024 * 1024;
/// Objects in a loaded document (checked after loading; the input cap bounds loading).
pub const PDF_MAX_OBJECTS: usize = 20_000;
/// Decompressed size of any one object or cross-reference stream while loading.
pub const PDF_MAX_STREAM: usize = 64 * 1024 * 1024;
/// Output documents produced by one split.
pub const PDF_MAX_PARTS: usize = 1_000;
/// Documents merged by one call.
pub const PDF_MAX_MERGE_FILES: usize = 100;
/// All documents merged by one call, together (each one is also at most `PDF_MAX_INPUT`).
pub const PDF_MAX_MERGE_INPUT: usize = 64 * 1024 * 1024;
/// Pages in a merged document.
pub const PDF_MAX_MERGE_PAGES: usize = 10_000;
/// Objects in a merged document.
pub const PDF_MAX_MERGE_OBJECTS: usize = 100_000;
/// Old + new text together.
pub const DIFF_MAX_BYTES: usize = 4 * 1024 * 1024;
/// Tokens (lines or words) per side.
pub const DIFF_MAX_TOKENS: usize = 200_000;
pub const DIFF_DEFAULT_RUNS: u32 = 2_000;
pub const DIFF_MAX_RUNS: u32 = 10_000;
pub const DIFF_MAX_CONTEXT: u32 = 100;
pub const DIFF_MAX_OUTPUT: usize = 16 * 1024 * 1024;

/// Stable error categories for modules with structured errors (M1 and later).
/// Mirrors the `error-code` enum each such module declares in its own WIT
/// (duplicated per world so that no component needs a shared runtime import).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    InvalidInput,
    UnsupportedFormat,
    UnsupportedOperation,
    LimitExceeded,
    MalformedData,
    IntegrityError,
    Encrypted,
    NotFound,
    InternalError,
}

impl ErrorCode {
    /// The WIT case name, also used by the CLI and in JS (`error.code`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid-input",
            Self::UnsupportedFormat => "unsupported-format",
            Self::UnsupportedOperation => "unsupported-operation",
            Self::LimitExceeded => "limit-exceeded",
            Self::MalformedData => "malformed-data",
            Self::IntegrityError => "integrity-error",
            Self::Encrypted => "encrypted",
            Self::NotFound => "not-found",
            Self::InternalError => "internal-error",
        }
    }
}

/// Native form of the WIT `toolkit-error` record. Messages must not contain host
/// paths or parser stack traces; `offset` is a byte (or, where documented, char) position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolkitError {
    pub code: ErrorCode,
    pub message: String,
    pub offset: Option<u32>,
}

impl ToolkitError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            offset: None,
        }
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }
    pub fn limit(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::LimitExceeded, message)
    }
    pub fn malformed(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::MalformedData, message)
    }
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::UnsupportedOperation, message)
    }
    pub fn unsupported_format(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::UnsupportedFormat, message)
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InternalError, message)
    }
    pub fn at(mut self, offset: usize) -> Self {
        self.offset = u32::try_from(offset).ok();
        self
    }
}

impl std::fmt::Display for ToolkitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)?;
        if let Some(offset) = self.offset {
            write!(f, " (at {offset})")?;
        }
        Ok(())
    }
}
impl std::error::Error for ToolkitError {}

/// Input size check with a structured `limit-exceeded` error.
pub fn check_input(len: usize, max: usize) -> Result<(), ToolkitError> {
    if len > max {
        Err(ToolkitError::limit(format!(
            "Input is {len} bytes; maximum is {max} bytes"
        )))
    } else {
        Ok(())
    }
}

/// Implements `From<toolkit_common::ToolkitError>` for a module's WIT-generated
/// `toolkit-error` type. Use inside the guest adapter: `toolkit_common::wit_error!(exports::api);`
#[macro_export]
macro_rules! wit_error {
    ($($api:ident)::+) => {
        impl From<$crate::ToolkitError> for $($api)::+::ToolkitError {
            fn from(e: $crate::ToolkitError) -> Self {
                use $($api)::+::ErrorCode as C;
                let code = match e.code {
                    $crate::ErrorCode::InvalidInput => C::InvalidInput,
                    $crate::ErrorCode::UnsupportedFormat => C::UnsupportedFormat,
                    $crate::ErrorCode::UnsupportedOperation => C::UnsupportedOperation,
                    $crate::ErrorCode::LimitExceeded => C::LimitExceeded,
                    $crate::ErrorCode::MalformedData => C::MalformedData,
                    $crate::ErrorCode::IntegrityError => C::IntegrityError,
                    $crate::ErrorCode::Encrypted => C::Encrypted,
                    $crate::ErrorCode::NotFound => C::NotFound,
                    $crate::ErrorCode::InternalError => C::InternalError,
                };
                Self { code, message: e.message, offset: e.offset }
            }
        }
    };
}

/// Lowercase hexadecimal encoding.
pub fn to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 15) as usize] as char);
    }
    out
}

/// Zero is `invalid-input`; over the edge or pixel cap is `limit-exceeded`.
pub fn check_dimensions(width: u32, height: u32) -> Result<(), ToolkitError> {
    if width == 0 || height == 0 {
        return Err(ToolkitError::invalid("Image dimensions must be positive"));
    }
    if width > IMAGE_MAX_EDGE
        || height > IMAGE_MAX_EDGE
        || u64::from(width) * u64::from(height) > IMAGE_MAX_PIXELS
    {
        return Err(ToolkitError::limit(format!(
            "Image exceeds {IMAGE_MAX_EDGE}px per edge or {IMAGE_MAX_PIXELS} pixels"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dimension_policy() {
        assert!(check_dimensions(4000, 4000).is_ok());
        assert_eq!(
            check_dimensions(4001, 4000).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
        assert_eq!(
            check_dimensions(0, 100).unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            check_dimensions(u32::MAX, u32::MAX).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
    }
    #[test]
    fn structured_errors() {
        let e = check_input(5, 4).unwrap_err();
        assert_eq!(e.code, ErrorCode::LimitExceeded);
        assert_eq!(
            ToolkitError::invalid("bad").at(3).to_string(),
            "invalid-input: bad (at 3)"
        );
        assert_eq!(to_hex(&[0, 0xab, 0xff]), "00abff");
    }
    #[test]
    fn byte_policy() {
        assert!(check_input(3, 3).is_ok());
        assert_eq!(
            check_input(4, 3).unwrap_err().message,
            "Input is 4 bytes; maximum is 3 bytes"
        );
    }
}
