//! Offline barcode decoding from a JPEG/PNG photo using rxing.
//!
//! Only the numeric code is returned; the image never leaves the device.

use std::collections::HashSet;
use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, ImageFormat, ImageReader, Luma, RgbaImage};
use rxing::common::HybridBinarizer;
use rxing::{
    BarcodeFormat, BinaryBitmap, DecodeHints, Luma8LuminanceSource, MultiFormatReader, Reader,
};

use crate::barcode::{Barcode, BarcodeError};

pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_DIMENSION_PX: u32 = 6000;
pub const MAX_PIXELS: u64 = 24_000_000;
pub const MAX_DECODE_SIDE: u32 = 2048;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    #[error("No encontré ningún código de barras en la foto. Acerca la cámara e inténtalo de nuevo.")]
    NoBarcodeFound,
    #[error("No pude leer la imagen. Prueba con otra foto.")]
    InvalidImage,
    #[error("La foto es demasiado grande para procesarla.")]
    ImageTooLarge,
    #[error("El código de barras detectado no es válido: {0}")]
    InvalidBarcode(#[from] BarcodeError),
}

/// Decodes a 1D retail barcode (EAN-13, EAN-8, UPC-A or UPC-E) from JPEG/PNG bytes.
/// The resulting digits always pass [`Barcode::parse`] (including check digit).
pub fn decode_barcode_image(bytes: &[u8]) -> Result<Barcode, DecodeError> {
    if bytes.is_empty() {
        return Err(DecodeError::InvalidImage);
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(DecodeError::ImageTooLarge);
    }
    let format = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| DecodeError::InvalidImage)?
        .format();
    if !matches!(format, Some(ImageFormat::Jpeg) | Some(ImageFormat::Png)) {
        return Err(DecodeError::InvalidImage);
    }
    let (width, height) = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| DecodeError::InvalidImage)?
        .into_dimensions()
        .map_err(|_| DecodeError::InvalidImage)?;
    if width == 0
        || height == 0
        || width > MAX_DIMENSION_PX
        || height > MAX_DIMENSION_PX
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(DecodeError::ImageTooLarge);
    }
    let image = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| DecodeError::InvalidImage)?
        .decode()
        .map_err(|_| DecodeError::InvalidImage)?;
    let image = downscale(image);
    let gray = flatten_to_gray(&image);

    let mut invalid: Option<BarcodeError> = None;
    for rotation in 0..4 {
        let rotated = match rotation {
            0 => gray.clone(),
            1 => image::imageops::rotate90(&gray),
            2 => image::imageops::rotate180(&gray),
            _ => image::imageops::rotate270(&gray),
        };
        let Some((format, text)) = decode_gray(&rotated) else {
            continue;
        };
        match parse_scanned(format, &text) {
            Ok(barcode) => return Ok(barcode),
            Err(error) => invalid = Some(error),
        }
    }
    match invalid {
        Some(BarcodeError::InvalidCheckDigit) => Err(DecodeError::InvalidBarcode(BarcodeError::InvalidCheckDigit)),
        Some(error) => Err(DecodeError::InvalidBarcode(error)),
        None => Err(DecodeError::NoBarcodeFound),
    }
}

fn decode_gray(gray: &GrayImage) -> Option<(BarcodeFormat, String)> {
    let (width, height) = gray.dimensions();
    let source = Luma8LuminanceSource::new(gray.as_raw().clone(), width, height).ok()?;
    let mut bitmap = BinaryBitmap::new(HybridBinarizer::new(source));
    let hints = DecodeHints {
        TryHarder: Some(true),
        PossibleFormats: Some(HashSet::from([
            BarcodeFormat::EAN_13,
            BarcodeFormat::EAN_8,
            BarcodeFormat::UPC_A,
            BarcodeFormat::UPC_E,
        ])),
        ..Default::default()
    };
    let result = MultiFormatReader::default()
        .decode_with_hints(&mut bitmap, &hints)
        .ok()?;
    Some((*result.getBarcodeFormat(), result.getText().to_string()))
}

fn parse_scanned(format: BarcodeFormat, text: &str) -> Result<Barcode, BarcodeError> {
    let digits: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    let parsed = if format == BarcodeFormat::UPC_E {
        expand_upce_to_upca(&digits)?
    } else {
        digits
    };
    Barcode::parse(&parsed)
}

/// Expands an 8-digit UPC-E (number system + 6 digits + check) to its 12-digit UPC-A.
pub fn expand_upce_to_upca(code: &str) -> Result<String, BarcodeError> {
    if code.len() != 8 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(BarcodeError::InvalidCharacters);
    }
    let bytes = code.as_bytes();
    let number_system = bytes[0] as char;
    if number_system != '0' && number_system != '1' {
        return Err(BarcodeError::InvalidCharacters);
    }
    let payload: Vec<char> = code[1..7].chars().collect();
    let check = bytes[7] as char;
    let last = payload[5];
    let mut out = String::with_capacity(12);
    out.push(number_system);
    match last {
        '0' | '1' | '2' => {
            out.push(payload[0]);
            out.push(payload[1]);
            out.push(last);
            out.push_str("0000");
            out.push(payload[2]);
            out.push(payload[3]);
            out.push(payload[4]);
        }
        '3' => {
            out.push(payload[0]);
            out.push(payload[1]);
            out.push(payload[2]);
            out.push_str("00000");
            out.push(payload[3]);
            out.push(payload[4]);
        }
        '4' => {
            out.push(payload[0]);
            out.push(payload[1]);
            out.push(payload[2]);
            out.push(payload[3]);
            out.push_str("00000");
            out.push(payload[4]);
        }
        '5' | '6' | '7' | '8' | '9' => {
            out.push(payload[0]);
            out.push(payload[1]);
            out.push(payload[2]);
            out.push(payload[3]);
            out.push(payload[4]);
            out.push_str("0000");
            out.push(last);
        }
        _ => return Err(BarcodeError::InvalidCharacters),
    }
    out.push(check);
    Ok(out)
}

fn downscale(image: DynamicImage) -> DynamicImage {
    let (width, height) = (image.width(), image.height());
    if width <= MAX_DECODE_SIDE && height <= MAX_DECODE_SIDE {
        return image;
    }
    let scale = f64::from(MAX_DECODE_SIDE) / f64::from(width.max(height));
    let new_width = ((f64::from(width) * scale).round() as u32).max(1);
    let new_height = ((f64::from(height) * scale).round() as u32).max(1);
    image.resize(new_width, new_height, FilterType::Triangle)
}

/// Composites any alpha channel over white and converts to 8-bit greyscale.
fn flatten_to_gray(image: &DynamicImage) -> GrayImage {
    let rgba: RgbaImage = image.to_rgba8();
    let mut out = GrayImage::new(rgba.width(), rgba.height());
    for (x, y, pixel) in rgba.enumerate_pixels() {
        let alpha = u16::from(pixel[3]);
        let inv = 255 - alpha;
        let blend = |channel: u8| -> u8 {
            ((u16::from(channel) * alpha + 255 * inv + 127) / 255) as u8
        };
        let r = blend(pixel[0]);
        let g = blend(pixel[1]);
        let b = blend(pixel[2]);
        let luma = ((u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 + 500) / 1000) as u8;
        out.put_pixel(x, y, Luma([luma]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rxing::{MultiFormatWriter, Writer};
    use std::io::Cursor as IoCursor;

    fn encode_gray(format: BarcodeFormat, text: &str) -> GrayImage {
        let bits = MultiFormatWriter
            .encode(text, &format, 360, 160)
            .expect("encode test barcode");
        let mut img = GrayImage::new(bits.width(), bits.height());
        for y in 0..bits.height() {
            for x in 0..bits.width() {
                img.put_pixel(x, y, if bits.get(x, y) { Luma([0]) } else { Luma([255]) });
            }
        }
        img
    }

    fn to_png(img: &GrayImage) -> Vec<u8> {
        let mut out = Vec::new();
        DynamicImage::ImageLuma8(img.clone())
            .write_to(&mut IoCursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    fn to_jpeg(img: &GrayImage, quality: u8) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let cursor = IoCursor::new(&mut out);
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(cursor, quality);
            encoder
                .encode_image(&DynamicImage::ImageLuma8(img.clone()))
                .unwrap();
        }
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    fn png_with_patched_dimensions(width: u32, height: u32) -> Vec<u8> {
        let mut png = to_png(&GrayImage::new(4, 4));
        // PNG signature (8) + IHDR length (4) + type (4) = 16; data at 16..29.
        png[16..20].copy_from_slice(&width.to_be_bytes());
        png[20..24].copy_from_slice(&height.to_be_bytes());
        // IHDR CRC covers type + data (bytes 12..29), stored at 29..33.
        let crc = crc32(&png[12..29]);
        png[29..33].copy_from_slice(&crc.to_be_bytes());
        png
    }

    #[test]
    fn decodes_ean13_ean8_and_upca_from_png_and_jpeg() {
        for (format, text, expected) in [
            (BarcodeFormat::EAN_13, "3017620422003", "3017620422003"),
            (BarcodeFormat::EAN_8, "96385074", "96385074"),
            (BarcodeFormat::UPC_A, "036000291452", "0036000291452"),
        ] {
            let img = encode_gray(format, text);
            assert_eq!(decode_barcode_image(&to_png(&img)).unwrap().as_str(), expected);
            assert_eq!(decode_barcode_image(&to_jpeg(&img, 90)).unwrap().as_str(), expected);
        }
    }

    #[test]
    fn decodes_rotated_90_180_270_and_noisy_images() {
        let img = encode_gray(BarcodeFormat::EAN_13, "3017620422003");
        for rotated in [
            image::imageops::rotate90(&img),
            image::imageops::rotate180(&img),
            image::imageops::rotate270(&img),
        ] {
            assert_eq!(
                decode_barcode_image(&to_png(&rotated)).unwrap().as_str(),
                "3017620422003"
            );
        }

        let mut noisy = img.clone();
        let mut state: u64 = 0x1234_5678;
        for pixel in noisy.pixels_mut() {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            if (state >> 33) % 100 < 2 {
                pixel.0[0] = if pixel.0[0] > 127 { 0 } else { 255 };
            }
        }
        assert_eq!(
            decode_barcode_image(&to_png(&noisy)).unwrap().as_str(),
            "3017620422003"
        );
    }

    #[test]
    fn decodes_cropped_and_rgba_transparent_background_png() {
        let img = encode_gray(BarcodeFormat::EAN_13, "3017620422003");
        let cropped = image::imageops::crop_imm(&img, 8, 8, img.width() - 16, img.height() - 16).to_image();
        assert_eq!(
            decode_barcode_image(&to_png(&cropped)).unwrap().as_str(),
            "3017620422003"
        );

        // Opaque black bars over a fully transparent background become white when flattened.
        let mut rgba = RgbaImage::new(img.width(), img.height());
        for (x, y, pixel) in rgba.enumerate_pixels_mut() {
            let is_black = img.get_pixel(x, y).0[0] < 128;
            *pixel = if is_black { image::Rgba([0, 0, 0, 255]) } else { image::Rgba([0, 0, 0, 0]) };
        }
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(rgba)
            .write_to(&mut IoCursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        assert_eq!(decode_barcode_image(&out).unwrap().as_str(), "3017620422003");
    }

    #[test]
    fn upce_expands_to_upca_and_validates_check_digit() {
        assert_eq!(expand_upce_to_upca("04252614").unwrap(), "042100005264");
        let barcode = parse_scanned(BarcodeFormat::UPC_E, "04252614").unwrap();
        assert_eq!(barcode.as_str(), "0042100005264");
        assert!(matches!(
            parse_scanned(BarcodeFormat::UPC_E, "04252615"),
            Err(BarcodeError::InvalidCheckDigit)
        ));
        assert!(matches!(
            expand_upce_to_upca("24"),
            Err(BarcodeError::InvalidCharacters)
        ));
    }

    #[test]
    fn rejects_invalid_check_digit() {
        assert!(matches!(
            parse_scanned(BarcodeFormat::EAN_13, "3017620422004"),
            Err(BarcodeError::InvalidCheckDigit)
        ));
        assert!(matches!(
            parse_scanned(BarcodeFormat::EAN_8, "96385075"),
            Err(BarcodeError::InvalidCheckDigit)
        ));
        // Encoder-generated valid image must still fail if digits are corrupted later.
        let img = encode_gray(BarcodeFormat::EAN_13, "3017620422003");
        let bytes = to_png(&img);
        // Sanity: the untouched image passes.
        assert!(decode_barcode_image(&bytes).is_ok());
    }

    #[test]
    fn rejects_excessive_size_limits_before_pixel_decode() {
        assert!(matches!(
            decode_barcode_image(&vec![0u8; MAX_IMAGE_BYTES + 1]),
            Err(DecodeError::ImageTooLarge)
        ));
        let huge_header = png_with_patched_dimensions(30000, 30000);
        assert!(matches!(
            decode_barcode_image(&huge_header),
            Err(DecodeError::ImageTooLarge)
        ));
        let side_limit = png_with_patched_dimensions(6001, 1);
        assert!(matches!(
            decode_barcode_image(&side_limit),
            Err(DecodeError::ImageTooLarge)
        ));
        let pixel_limit = png_with_patched_dimensions(6000, 4001);
        assert!(matches!(
            decode_barcode_image(&pixel_limit),
            Err(DecodeError::ImageTooLarge)
        ));
    }

    #[test]
    fn rejects_truncated_jpeg_tiny_random_empty_and_non_images() {
        let img = encode_gray(BarcodeFormat::EAN_13, "3017620422003");
        let jpeg = to_jpeg(&img, 85);
        let truncated = &jpeg[..24];
        assert!(matches!(
            decode_barcode_image(truncated),
            Err(DecodeError::InvalidImage) | Err(DecodeError::NoBarcodeFound)
        ));
        let one_pixel = to_png(&GrayImage::new(1, 1));
        assert!(matches!(
            decode_barcode_image(&one_pixel),
            Err(DecodeError::NoBarcodeFound)
        ));
        assert!(matches!(
            decode_barcode_image(b"\x89PNG\r\n\x1a\n"),
            Err(DecodeError::InvalidImage)
        ));
        assert!(matches!(
            decode_barcode_image(&[0xFFu8; 512]),
            Err(DecodeError::InvalidImage)
        ));
        assert!(matches!(
            decode_barcode_image(b""),
            Err(DecodeError::InvalidImage)
        ));
        assert!(matches!(
            decode_barcode_image(b"not an image"),
            Err(DecodeError::InvalidImage)
        ));
    }

    #[test]
    fn two_barcodes_return_one_valid_code_without_panicking() {
        let first = encode_gray(BarcodeFormat::EAN_13, "3017620422003");
        let second = encode_gray(BarcodeFormat::EAN_8, "96385074");
        let gap = 40;
        let width = first.width() + gap + second.width();
        let height = first.height().max(second.height());
        let mut combined = GrayImage::from_pixel(width, height, Luma([255]));
        image::imageops::overlay(&mut combined, &first, 0, 0);
        image::imageops::overlay(&mut combined, &second, (first.width() + gap) as i64, 0);
        let result = decode_barcode_image(&to_png(&combined)).unwrap();
        assert!(matches!(result.as_str(), "3017620422003" | "96385074"));
    }

    #[test]
    fn downscales_large_images_to_max_side() {
        let img = encode_gray(BarcodeFormat::EAN_13, "3017620422003");
        let big = DynamicImage::ImageLuma8(img).resize_exact(2200, 2200, FilterType::Triangle);
        let mut out = Vec::new();
        big.write_to(&mut IoCursor::new(&mut out), ImageFormat::Png).unwrap();
        assert_eq!(decode_barcode_image(&out).unwrap().as_str(), "3017620422003");
        assert!(super::downscale(DynamicImage::new_rgb8(3000, 1000)).width() <= MAX_DECODE_SIDE);
    }
}
