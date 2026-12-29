//! Decodifica e preparazione delle immagini, solo in memoria.

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, imageops::FilterType};
use thiserror::Error;

/// Lato lungo massimo passato ai motori di riconoscimento.
pub(crate) const MAX_SIDE: u32 = 2000;

#[derive(Debug, Error)]
pub enum ImageError {
    #[error("formato immagine non riconosciuto: usa JPEG, PNG o WebP")]
    UnsupportedFormat,
    #[error("immagine troppo grande: usa una foto con meno pixel")]
    TooLarge,
    #[error("immagine non leggibile: {0}")]
    Decode(String),
    #[error("preparazione dell'immagine non riuscita: {0}")]
    Encode(String),
}

/// Decodifica, applica l'orientamento EXIF e riduce il lato lungo a [`MAX_SIDE`].
pub(crate) fn load(bytes: &[u8]) -> Result<DynamicImage, ImageError> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| ImageError::Decode(e.to_string()))?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
    ) {
        return Err(ImageError::UnsupportedFormat);
    }
    let decode = |e: image::ImageError| ImageError::Decode(e.to_string());
    let mut decoder = reader.into_decoder().map_err(decode)?;
    // `from_decoder` non lo controlla: un'intestazione con dimensioni enormi esaurirebbe la
    // memoria.
    let mut limits = Limits::default();
    limits
        .reserve(decoder.total_bytes())
        .and_then(|()| decoder.set_limits(limits))
        .map_err(|_| ImageError::TooLarge)?;
    // Un EXIF illeggibile non deve impedire la lettura della foto.
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).map_err(decode)?;
    if image.width().max(image.height()) > MAX_SIDE {
        image = image.resize(MAX_SIDE, MAX_SIDE, FilterType::Triangle);
    }
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Ok(image)
}

pub(crate) fn to_png(image: &DynamicImage) -> Result<Vec<u8>, ImageError> {
    let mut out = Cursor::new(Vec::new());
    image
        .to_rgb8()
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|e| ImageError::Encode(e.to_string()))?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn resizes_keeping_proportions() {
        let big = DynamicImage::ImageRgb8(RgbImage::from_pixel(3000, 1500, Rgb([9, 9, 9])));
        let loaded = load(&to_png(&big).unwrap()).unwrap();
        assert_eq!((loaded.width(), loaded.height()), (2000, 1000));
        let small = DynamicImage::ImageRgb8(RgbImage::from_pixel(30, 20, Rgb([9, 9, 9])));
        let loaded = load(&to_png(&small).unwrap()).unwrap();
        assert_eq!((loaded.width(), loaded.height()), (30, 20));
    }

    #[test]
    fn applies_exif_orientation() {
        let mut jpeg = Cursor::new(Vec::new());
        RgbImage::from_pixel(40, 20, Rgb([200, 10, 10]))
            .write_to(&mut jpeg, ImageFormat::Jpeg)
            .unwrap();
        let jpeg = jpeg.into_inner();
        // Segmento APP1 minimo: TIFF big endian con il solo tag Orientation = 6 (90°).
        let mut exif =
            b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".to_vec();
        let mut segment = vec![0xFF, 0xE1];
        segment.extend(u16::try_from(exif.len() + 2).unwrap().to_be_bytes());
        segment.append(&mut exif);
        let mut rotated = jpeg[..2].to_vec();
        rotated.extend(segment);
        rotated.extend(&jpeg[2..]);
        let loaded = load(&rotated).unwrap();
        assert_eq!((loaded.width(), loaded.height()), (20, 40));
    }

    #[test]
    fn rejects_huge_declared_size() {
        let mut png = to_png(&DynamicImage::new_rgb8(2, 2)).unwrap();
        // IHDR: tipo a 12, larghezza e altezza da 16 a 24, CRC da 29 a 33.
        png[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        png[20..24].copy_from_slice(&60_000u32.to_be_bytes());
        let crc = !png[12..29].iter().fold(u32::MAX, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |c, _| {
                if c & 1 == 1 {
                    (c >> 1) ^ 0xEDB8_8320
                } else {
                    c >> 1
                }
            })
        });
        png[29..33].copy_from_slice(&crc.to_be_bytes());
        let result = load(&png);
        assert!(matches!(result, Err(ImageError::TooLarge)), "{result:?}");
    }

    #[test]
    fn rejects_other_data() {
        assert!(matches!(
            load(b"%PDF-1.7"),
            Err(ImageError::UnsupportedFormat)
        ));
        assert!(matches!(
            load(b"\x89PNG\r\n\x1a\nxx"),
            Err(ImageError::Decode(_))
        ));
    }
}
