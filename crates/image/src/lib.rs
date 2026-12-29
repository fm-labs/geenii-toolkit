//! Still-image transcoding using pure Rust codecs, with bounded dimensions.
//! PNG and WebP are lossless; JPEG is lossy and flattened onto white.
use image::ImageError;
use image::{
    codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageFormat, ImageReader, Limits,
};
use std::io::Cursor;
use toolkit_common::{
    check_dimensions, check_input, ToolkitError, IMAGE_MAX_BYTES, IMAGE_MAX_EDGE, IMAGE_MAX_OUTPUT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Webp,
}

impl Format {
    fn image_format(self) -> ImageFormat {
        match self {
            Self::Png => ImageFormat::Png,
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Webp => ImageFormat::WebP,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
    pub format: Format,
}
/// Codec errors by cause: limits, unsupported features, everything else is a damaged file.
fn codec_error(context: &str, e: ImageError) -> ToolkitError {
    match e {
        ImageError::Limits(_) => ToolkitError::limit(format!("{context}: {e}")),
        ImageError::Unsupported(_) => ToolkitError::unsupported_format(format!("{context}: {e}")),
        ImageError::Parameter(_) => ToolkitError::invalid(format!("{context}: {e}")),
        ImageError::Encoding(_) => ToolkitError::internal(format!("{context}: {e}")),
        ImageError::Decoding(_) | ImageError::IoError(_) => {
            ToolkitError::malformed(format!("{context}: {e}"))
        }
    }
}
fn format(input: &[u8]) -> Result<Format, ToolkitError> {
    check_input(input.len(), IMAGE_MAX_BYTES)?;
    let unsupported =
        || ToolkitError::unsupported_format("Unsupported image format; use PNG, JPEG or WebP");
    match image::guess_format(input).map_err(|_| unsupported())? {
        ImageFormat::Png => Ok(Format::Png),
        ImageFormat::Jpeg => Ok(Format::Jpeg),
        ImageFormat::WebP => Ok(Format::Webp),
        _ => Err(unsupported()),
    }
}
fn reader(input: &[u8], f: Format) -> ImageReader<Cursor<&[u8]>> {
    let mut r = ImageReader::with_format(Cursor::new(input), f.image_format());
    let mut limits = Limits::default();
    limits.max_image_width = Some(IMAGE_MAX_EDGE);
    limits.max_image_height = Some(IMAGE_MAX_EDGE);
    limits.max_alloc = Some(128 * 1024 * 1024);
    r.limits(limits);
    r
}
pub fn probe(input: &[u8]) -> Result<ImageInfo, ToolkitError> {
    let f = format(input)?;
    let (width, height) = reader(input, f)
        .into_dimensions()
        .map_err(|e| codec_error("Image header", e))?;
    check_dimensions(width, height)?;
    Ok(ImageInfo {
        width,
        height,
        format: f,
    })
}
fn decode(input: &[u8]) -> Result<DynamicImage, ToolkitError> {
    let info = probe(input)?;
    let img = reader(input, info.format)
        .decode()
        .map_err(|e| codec_error("Decode", e))?;
    check_dimensions(img.width(), img.height())?;
    // The starter deliberately uses a consistent 8-bit RGBA working pixel format.
    Ok(DynamicImage::ImageRgba8(img.into_rgba8()))
}
fn validate_quality(quality: u8) -> Result<(), ToolkitError> {
    if (1..=100).contains(&quality) {
        Ok(())
    } else {
        Err(ToolkitError::invalid("JPEG quality must be 1..100"))
    }
}
fn encode(img: DynamicImage, target: Format, quality: u8) -> Result<Vec<u8>, ToolkitError> {
    let mut out = Cursor::new(Vec::new());
    match target {
        Format::Jpeg => {
            // JPEG has no alpha channel. Composite over white rather than discarding alpha.
            let rgba = img.into_rgba8();
            let rgb = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
                let p = rgba.get_pixel(x, y).0;
                let a = u32::from(p[3]);
                let blend =
                    |channel: u8| ((u32::from(channel) * a + 255 * (255 - a) + 127) / 255) as u8;
                image::Rgb([blend(p[0]), blend(p[1]), blend(p[2])])
            });
            JpegEncoder::new_with_quality(&mut out, quality)
                .encode_image(&rgb)
                .map_err(|e| codec_error("JPEG encode", e))?;
        }
        Format::Png | Format::Webp => {
            img.write_to(&mut out, target.image_format())
                .map_err(|e| codec_error("Encode", e))?;
        }
    }
    let bytes = out.into_inner();
    if bytes.len() > IMAGE_MAX_OUTPUT {
        return Err(ToolkitError::limit(format!(
            "Encoded image exceeds {IMAGE_MAX_OUTPUT} bytes"
        )));
    }
    Ok(bytes)
}
pub fn convert(input: &[u8], target: Format, quality: u8) -> Result<Vec<u8>, ToolkitError> {
    validate_quality(quality)?;
    encode(decode(input)?, target, quality)
}
/// Resize to exactly width × height (may distort aspect ratio).
pub fn resize(
    input: &[u8],
    width: u32,
    height: u32,
    target: Format,
    quality: u8,
) -> Result<Vec<u8>, ToolkitError> {
    check_dimensions(width, height)?;
    validate_quality(quality)?;
    let img = decode(input)?.resize_exact(width, height, FilterType::Triangle);
    encode(img, target, quality)
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "image" });
    use exports::api::{Format, Guest, ImageInfo, ToolkitError};
    toolkit_common::wit_error!(exports::api);
    struct Component;
    fn native(f: Format) -> super::Format {
        match f {
            Format::Png => super::Format::Png,
            Format::Jpeg => super::Format::Jpeg,
            Format::Webp => super::Format::Webp,
        }
    }
    fn wit(f: super::Format) -> Format {
        match f {
            super::Format::Png => Format::Png,
            super::Format::Jpeg => Format::Jpeg,
            super::Format::Webp => Format::Webp,
        }
    }
    impl Guest for Component {
        fn probe(input: Vec<u8>) -> Result<ImageInfo, ToolkitError> {
            let i = super::probe(&input)?;
            Ok(ImageInfo {
                width: i.width,
                height: i.height,
                format: wit(i.format),
            })
        }
        fn convert(input: Vec<u8>, target: Format, quality: u8) -> Result<Vec<u8>, ToolkitError> {
            Ok(super::convert(&input, native(target), quality)?)
        }
        fn resize(
            input: Vec<u8>,
            width: u32,
            height: u32,
            target: Format,
            quality: u8,
        ) -> Result<Vec<u8>, ToolkitError> {
            Ok(super::resize(
                &input,
                width,
                height,
                native(target),
                quality,
            )?)
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Vec<u8> {
        let img = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            8,
            6,
            image::Rgba([2, 20, 200, 160]),
        ));
        encode(img, Format::Png, 85).unwrap()
    }
    #[test]
    fn converts_all_formats() {
        let png = fixture();
        for f in [Format::Png, Format::Jpeg, Format::Webp] {
            let bytes = convert(&png, f, 85).unwrap();
            assert_eq!(
                probe(&bytes).unwrap(),
                ImageInfo {
                    width: 8,
                    height: 6,
                    format: f
                }
            );
        }
    }
    #[test]
    fn resize_and_invalid_input() {
        let resized = resize(&fixture(), 4, 3, Format::Png, 85).unwrap();
        assert_eq!(
            (
                probe(&resized).unwrap().width,
                probe(&resized).unwrap().height
            ),
            (4, 3)
        );
        use toolkit_common::ErrorCode;
        assert_eq!(
            resize(&fixture(), 0, 3, Format::Png, 85).unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            resize(&fixture(), 9000, 3, Format::Png, 85)
                .unwrap_err()
                .code,
            ErrorCode::LimitExceeded
        );
        assert_eq!(
            convert(&fixture(), Format::Jpeg, 0).unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            convert(b"not an image", Format::Webp, 85).unwrap_err().code,
            ErrorCode::UnsupportedFormat
        );
        assert_eq!(
            convert(b"GIF89a\x01\0\x01\0", Format::Png, 85)
                .unwrap_err()
                .code,
            ErrorCode::UnsupportedFormat
        );
        // A PNG cut off after its header: recognized, but damaged.
        let png = fixture();
        assert_eq!(
            convert(&png[..png.len() - 20], Format::Png, 85)
                .unwrap_err()
                .code,
            ErrorCode::MalformedData
        );
    }
    #[test]
    fn flatten_onto_white() {
        let transparent = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            16,
            16,
            image::Rgba([0, 0, 0, 0]),
        ));
        let jpeg = encode(transparent, Format::Jpeg, 100).unwrap();
        assert!(decode(&jpeg)
            .unwrap()
            .to_rgb8()
            .get_pixel(0, 0)
            .0
            .iter()
            .all(|c| *c >= 250));
    }
}
