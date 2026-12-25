#![allow(non_upper_case_globals)]
use anyhow::{Context, Result};
use image::ImageDecoder;
use std::path::Path;

// orientation-aware decode and perceptual primitives adapted from videre
// (Apache-2.0, aegea-dev/videre)
pub fn decode_oriented_file(path: &Path) -> Result<image::DynamicImage> {
    let reader = std::io::BufReader::new(std::fs::File::open(path)?);
    let decoder = image::ImageReader::new(reader)
        .with_guessed_format()?
        .into_decoder()?;
    decode_decoder(decoder)
}

fn decode_decoder<D: ImageDecoder>(mut decoder: D) -> Result<image::DynamicImage> {
    let mut orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    if matches!(orientation, image::metadata::Orientation::NoTransforms)
        && let Ok(Some(chunk)) = decoder.exif_metadata()
        && let Some(from_exif) = image::metadata::Orientation::from_exif_chunk(&chunk)
    {
        orientation = from_exif;
    }
    let mut img = image::DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img)
}

pub fn dhash(image: &image::DynamicImage) -> u64 {
    let small = image::imageops::resize(
        &image.to_luma8(),
        9,
        8,
        image::imageops::FilterType::Lanczos3,
    );
    let mut hash = 0u64;
    for row in 0..8u32 {
        for col in 0..8u32 {
            let left = small.get_pixel(col, row)[0];
            let right = small.get_pixel(col + 1, row)[0];
            hash = (hash << 1) | u64::from(left > right);
        }
    }
    hash
}

pub const signature_side: usize = 64;

pub fn luma(image: &image::DynamicImage) -> Vec<u8> {
    let side = signature_side as u32;
    image::imageops::resize(
        &image.to_luma8(),
        side,
        side,
        image::imageops::FilterType::Lanczos3,
    )
    .into_raw()
}

pub fn signature_mad(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return f32::INFINITY;
    }
    let sum: u64 = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as u64).sum();
    sum as f32 / a.len() as f32
}

#[derive(Debug, Clone)]
pub struct Signature {
    pub dhash: u64,
    pub width: u32,
    pub height: u32,
    pub luma: Vec<u8>,
}

impl Signature {
    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height.max(1) as f32
    }

    pub fn pixels(&self) -> u64 {
        self.width as u64 * self.height as u64
    }
}

pub fn load_image(path: &Path) -> Result<image::DynamicImage> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match decode_oriented_file(path) {
        Ok(img) => Ok(img),
        Err(primary) if matches!(ext.as_str(), "heic" | "heif" | "avif") => {
            let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
            crate::heif::decode_bytes(&bytes)
                .with_context(|| format!("decode {} ({}; {primary:#})", path.display(), ext))
        }
        Err(e) => Err(e).with_context(|| format!("decode {}", path.display())),
    }
}

pub fn compute(path: &Path) -> Result<Signature> {
    let img = load_image(path)?;
    Ok(Signature {
        dhash: dhash(&img),
        width: img.width(),
        height: img.height(),
        luma: luma(&img),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mad_zero_identical() {
        let a = vec![10u8; 16];
        assert_eq!(signature_mad(&a, &a), 0.0);
        assert_eq!(signature_mad(&a, &[0u8; 16]), 10.0);
        assert!(signature_mad(&a, &[0u8; 8]).is_infinite());
    }

    #[test]
    fn dhash_stable_on_generated_image() {
        let mut img = image::RgbImage::new(16, 16);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = image::Rgb([(x * 16) as u8, (y * 16) as u8, 0]);
        }
        let dynimg = image::DynamicImage::ImageRgb8(img);
        let h1 = dhash(&dynimg);
        let h2 = dhash(&dynimg);
        assert_eq!(h1, h2);
        assert_eq!(luma(&dynimg).len(), signature_side * signature_side);
    }
}
