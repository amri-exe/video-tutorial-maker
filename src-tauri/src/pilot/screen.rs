//! "Mata" pilot: screenshot monitor utama yang sudah diperkecil.

use std::io::Cursor;

use base64::Engine;
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageEncoder, RgbImage};

use crate::error::{AppError, AppResult, ErrorCode};

use super::geometry::{Scale, IMAGE_MAX_LONG_EDGE};

/// Satu screenshot siap kirim. `png_base64` tidak pernah ditulis ke log atau berkas.
#[derive(Clone)]
pub struct Capture {
    pub png_base64: String,
    pub scale: Scale,
}

impl std::fmt::Debug for Capture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Capture")
            .field("scale", &self.scale)
            .finish_non_exhaustive()
    }
}

pub trait Screen: Send {
    fn capture(&mut self) -> AppResult<Capture>;
}

fn device_error(detail: &str) -> AppError {
    AppError::with_detail(ErrorCode::PilotDevice, detail)
}

/// Mengubah piksel layar (urutan B, G, R, A dari atas ke bawah) menjadi PNG
/// yang sudah diperkecil.
pub fn encode_bgra(bgra: &[u8], width: u32, height: u32) -> AppResult<Capture> {
    let expected = width as usize * height as usize * 4;
    if width == 0 || height == 0 || bgra.len() != expected {
        return Err(device_error("screenshot"));
    }
    let rgb: Vec<u8> = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| [pixel[2], pixel[1], pixel[0]])
        .collect();
    let full = RgbImage::from_raw(width, height, rgb).ok_or_else(|| device_error("screenshot"))?;
    let scale = Scale::fit(width, height, IMAGE_MAX_LONG_EDGE);
    let small = if (scale.image_width, scale.image_height) == (width, height) {
        full
    } else {
        image::imageops::resize(
            &full,
            scale.image_width,
            scale.image_height,
            FilterType::Triangle,
        )
    };
    let mut png = Cursor::new(Vec::new());
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, PngFilter::Adaptive)
        .write_image(
            small.as_raw(),
            small.width(),
            small.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|_| device_error("screenshot"))?;
    Ok(Capture {
        png_base64: base64::engine::general_purpose::STANDARD.encode(png.into_inner()),
        scale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_a_downscaled_png_with_the_right_colours() {
        // Layar 2560×1440 berwarna merah murni (B=0, G=0, R=255).
        let (width, height) = (2560u32, 1440u32);
        let bgra: Vec<u8> = [0u8, 0, 255, 255].repeat((width * height) as usize);
        let capture = encode_bgra(&bgra, width, height).unwrap();
        assert_eq!(
            (capture.scale.image_width, capture.scale.image_height),
            (1280, 720)
        );

        let png = base64::engine::general_purpose::STANDARD
            .decode(&capture.png_base64)
            .unwrap();
        let decoded = image::load_from_memory(&png).unwrap().to_rgb8();
        assert_eq!((decoded.width(), decoded.height()), (1280, 720));
        assert_eq!(decoded.get_pixel(640, 360).0, [255, 0, 0]);
        // Debug tidak boleh membocorkan isi layar.
        assert!(!format!("{capture:?}").contains(&capture.png_base64[..16]));
    }

    #[test]
    fn rejects_buffers_of_the_wrong_size() {
        assert!(encode_bgra(&[0; 12], 2, 2).is_err());
        assert!(encode_bgra(&[], 0, 0).is_err());
    }
}
