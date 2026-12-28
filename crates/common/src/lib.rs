//! Shared resource policy; no host I/O or runtime dependencies.
pub const TEXT_MAX_BYTES: usize = 4 * 1024 * 1024;
pub const INSPECT_MAX_BYTES: usize = 64 * 1024 * 1024;
pub const IMAGE_MAX_BYTES: usize = 32 * 1024 * 1024;
pub const IMAGE_MAX_OUTPUT: usize = 64 * 1024 * 1024;
pub const IMAGE_MAX_EDGE: u32 = 8192;
pub const IMAGE_MAX_PIXELS: u64 = 16_000_000;
pub const TOP_MAX: u32 = 100;

pub fn check_bytes(len: usize, max: usize) -> Result<(), String> {
    if len > max {
        Err(format!("Input is {len} bytes; maximum is {max} bytes"))
    } else {
        Ok(())
    }
}

pub fn check_dimensions(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("Image dimensions must be positive".into());
    }
    if width > IMAGE_MAX_EDGE || height > IMAGE_MAX_EDGE
        || u64::from(width) * u64::from(height) > IMAGE_MAX_PIXELS
    {
        return Err(format!("Image exceeds {IMAGE_MAX_EDGE}px per edge or {IMAGE_MAX_PIXELS} pixels"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dimension_policy() {
        assert!(check_dimensions(4000, 4000).is_ok());
        assert!(check_dimensions(4001, 4000).is_err());
        assert!(check_dimensions(0, 100).is_err());
        assert!(check_dimensions(u32::MAX, u32::MAX).is_err());
    }
    #[test]
    fn byte_policy() {
        assert!(check_bytes(3, 3).is_ok());
        assert!(check_bytes(4, 3).is_err());
    }
}
