//! Golden image helpers (`design.md:584`).
//!
//! Provides a perceptual-hash comparator so rendered pages can be compared
//! across platforms without requiring bit-exact PNG output.

use image::{DynamicImage, GrayImage, ImageReader};
use std::path::Path;

/// Errors raised by golden-image comparison.
#[derive(Debug, thiserror::Error)]
pub enum GoldenError {
    #[error("cannot read image: {0}")]
    ReadError(String),
    #[error("images have different dimensions: {0}x{1} vs {2}x{3}")]
    SizeMismatch(u32, u32, u32, u32),
    #[error("perceptual hash distance {distance} exceeds threshold {threshold}")]
    HashMismatch { distance: u32, threshold: u32 },
}

/// Compute a difference hash (dHash) of `image` resized to 32x32.
///
/// The hash is built by comparing adjacent grayscale columns, yielding a
/// 31-bit value per row and 31 rows, i.e. 961 bits. Hamming distance between
/// two hashes estimates visual similarity.
pub fn perceptual_hash(image: &DynamicImage) -> Vec<u8> {
    let gray: GrayImage = image
        .resize_exact(32, 32, image::imageops::Lanczos3)
        .to_luma8();
    let mut bits = Vec::with_capacity(961);
    for y in 0..31 {
        for x in 0..31 {
            let left = gray.get_pixel(x, y)[0];
            let right = gray.get_pixel(x + 1, y)[0];
            bits.push(if right > left { 1 } else { 0 });
        }
    }
    bits_to_bytes(bits)
}

fn bits_to_bytes(bits: Vec<u8>) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(bits.len().div_ceil(8));
    for chunk in bits.chunks(8) {
        let mut byte = 0u8;
        for (i, &bit) in chunk.iter().enumerate() {
            byte |= bit << (7 - i);
        }
        bytes.push(byte);
    }
    bytes
}

/// Load an image from `path`.
pub fn load_image(path: &Path) -> Result<DynamicImage, GoldenError> {
    ImageReader::open(path)
        .map_err(|e| GoldenError::ReadError(e.to_string()))?
        .decode()
        .map_err(|e| GoldenError::ReadError(e.to_string()))
}

/// Compute the Hamming distance between two byte hashes.
pub fn hamming_distance(a: &[u8], b: &[u8]) -> u32 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (x ^ y).count_ones())
        .sum()
}

/// Compare two PNG images and return Ok if their perceptual distance is within
/// `threshold`.
pub fn compare_images(actual: &Path, expected: &Path, threshold: u32) -> Result<(), GoldenError> {
    let a = load_image(actual)?;
    let b = load_image(expected)?;
    if a.width() != b.width() || a.height() != b.height() {
        return Err(GoldenError::SizeMismatch(
            a.width(),
            a.height(),
            b.width(),
            b.height(),
        ));
    }
    let ha = perceptual_hash(&a);
    let hb = perceptual_hash(&b);
    let distance = hamming_distance(&ha, &hb);
    if distance > threshold {
        return Err(GoldenError::HashMismatch {
            distance,
            threshold,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn identical_images_have_zero_distance() {
        let img = ImageBuffer::from_pixel(64, 64, Rgba([128, 128, 128, 255]));
        let hash = perceptual_hash(&DynamicImage::ImageRgba8(img));
        assert_eq!(hamming_distance(&hash, &hash), 0);
    }

    #[test]
    fn different_images_have_non_zero_distance() {
        let a = ImageBuffer::from_pixel(64, 64, Rgba([0, 0, 0, 255]));
        let mut b = ImageBuffer::from_pixel(64, 64, Rgba([0, 0, 0, 255]));
        // Paint a bright stripe on the right half of b.
        for x in 32..64 {
            for y in 0..64 {
                b.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let ha = perceptual_hash(&DynamicImage::ImageRgba8(a));
        let hb = perceptual_hash(&DynamicImage::ImageRgba8(b));
        assert!(hamming_distance(&ha, &hb) > 0);
    }
}
