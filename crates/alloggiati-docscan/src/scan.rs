//! Orchestrazione: immagine -> testo -> dati.

use async_trait::async_trait;
use image::DynamicImage;
use jiff::civil::Date;
use thiserror::Error;

use crate::OllamaVlm;
use crate::extract::extract_from_text;
use crate::imaging::{self, ImageError};
use crate::types::ScannedDocument;

/// Motore OCR: riceve i byte di un'immagine (JPEG, PNG o WebP) e restituisce il testo,
/// una riga stampata per riga.
#[async_trait]
pub trait OcrEngine: Send + Sync {
    async fn recognize(&self, image: &[u8]) -> Result<String, OcrError>;
    fn name(&self) -> &'static str;
}

#[derive(Debug, Error)]
pub enum OcrError {
    #[error("modelli OCR mancanti: scaricali dalle impostazioni")]
    ModelsMissing,
    #[error("modello OCR non caricabile, eliminalo e scaricalo di nuovo: {0}")]
    ModelLoad(String),
    #[error("download del modello OCR non riuscito: {0}")]
    Download(String),
    #[error("errore di accesso ai file dei modelli OCR: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Image(#[from] ImageError),
    #[error("riconoscimento del testo non riuscito: {0}")]
    Recognition(String),
}

#[derive(Debug, Error)]
pub enum ScanError {
    #[error(transparent)]
    Image(#[from] ImageError),
    #[error(transparent)]
    Ocr(#[from] OcrError),
    #[error("elaborazione interrotta")]
    Interrupted,
}

/// Legge un documento da una foto. Va eseguita in un runtime tokio.
///
/// Se la MRZ non si trova riprova con l'immagine ruotata di 180°. Il VLM, se presente,
/// riempie solo i campi rimasti vuoti; un suo errore diventa un avviso.
pub async fn scan(
    image: &[u8],
    ocr: &dyn OcrEngine,
    vlm: Option<&OllamaVlm>,
    today: Date,
) -> Result<ScannedDocument, ScanError> {
    let bytes = image.to_vec();
    let (decoded, upright) = blocking(move || {
        let decoded = imaging::load(&bytes)?;
        let png = imaging::to_png(&decoded)?;
        Ok((decoded, png))
    })
    .await?;
    let text = ocr.recognize(&upright).await?;
    let mut doc = extract_from_text(&text, today);
    let mut chosen = upright;
    if !has_mrz(&text, today) {
        let rotated = blocking(move || rotated_png(&decoded)).await?;
        match ocr.recognize(&rotated).await {
            Ok(text) => {
                let other = extract_from_text(&text, today);
                if has_mrz(&text, today) || other.filled() > doc.filled() {
                    doc = other;
                    chosen = rotated;
                }
            }
            Err(error) => {
                tracing::warn!(engine = ocr.name(), %error, "OCR sull'immagine ruotata non riuscito");
            }
        }
    }
    fill_with_vlm(&mut doc, &chosen, vlm, today).await;
    Ok(doc)
}

fn has_mrz(text: &str, today: Date) -> bool {
    crate::mrz::find_in_text_at(text, today).is_some()
}

fn rotated_png(image: &DynamicImage) -> Result<Vec<u8>, ImageError> {
    imaging::to_png(&image.rotate180())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ImageError> + Send + 'static,
) -> Result<T, ScanError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| ScanError::Interrupted)?
        .map_err(ScanError::from)
}

#[cfg(feature = "ollama")]
async fn fill_with_vlm(
    doc: &mut ScannedDocument,
    image: &[u8],
    vlm: Option<&OllamaVlm>,
    today: Date,
) {
    let Some(vlm) = vlm else { return };
    match vlm.extract(image).await {
        Ok(extraction) => extraction.fill(doc, today),
        Err(error) => doc.warnings.push(format!(
            "Lettura con il modello locale non riuscita: {error}."
        )),
    }
}

#[cfg(not(feature = "ollama"))]
async fn fill_with_vlm(_: &mut ScannedDocument, _: &[u8], _: Option<&OllamaVlm>, _: Date) {}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    use jiff::civil::date;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const TODAY: Date = date(2026, 12, 29);
    const MRZ: &str = "C<ITACA00000AA4<<<<<<<<<<<<<<<\n6412308F2212304ITA<<<<<<<<<<<0\nROSSI<<BIANCA<<<<<<<<<<<<<<<<<";

    /// "Legge" la MRZ solo se l'angolo in alto a sinistra è nero.
    struct CornerOcr {
        calls: AtomicUsize,
        otherwise: Result<&'static str, ()>,
    }

    #[async_trait]
    impl OcrEngine for CornerOcr {
        async fn recognize(&self, image: &[u8]) -> Result<String, OcrError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let image = imaging::load(image)?.to_rgb8();
            if image.get_pixel(0, 0).0 == [0, 0, 0] {
                return Ok(MRZ.to_string());
            }
            self.otherwise
                .map(str::to_string)
                .map_err(|()| OcrError::Recognition("prova".into()))
        }

        fn name(&self) -> &'static str {
            "corner"
        }
    }

    fn photo(black_corner: Option<(u32, u32)>) -> Vec<u8> {
        let mut image = RgbImage::from_pixel(60, 40, Rgb([255, 255, 255]));
        if let Some((x, y)) = black_corner {
            image.put_pixel(x, y, Rgb([0, 0, 0]));
        }
        imaging::to_png(&DynamicImage::ImageRgb8(image)).unwrap()
    }

    fn engine(otherwise: Result<&'static str, ()>) -> CornerOcr {
        CornerOcr {
            calls: AtomicUsize::new(0),
            otherwise,
        }
    }

    #[tokio::test]
    async fn upright_image_is_read_once() {
        let ocr = engine(Ok(""));
        let doc = scan(&photo(Some((0, 0))), &ocr, None, TODAY).await.unwrap();
        assert_eq!(doc.surname.value.as_deref(), Some("ROSSI"));
        assert_eq!(ocr.calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn upside_down_image_is_retried() {
        let ocr = engine(Ok("COGNOME\nILLEGGIBILE"));
        let doc = scan(&photo(Some((59, 39))), &ocr, None, TODAY)
            .await
            .unwrap();
        assert_eq!(doc.surname.value.as_deref(), Some("ROSSI"));
        assert_eq!(ocr.calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn front_side_without_mrz_keeps_labels() {
        let ocr = engine(Ok("COMUNE DI\nTIVOLI"));
        let doc = scan(&photo(None), &ocr, None, TODAY).await.unwrap();
        assert_eq!(doc.issue_place_text.value.as_deref(), Some("TIVOLI"));
    }

    #[tokio::test]
    async fn errors_are_typed() {
        let ocr = engine(Err(()));
        assert!(matches!(
            scan(&photo(None), &ocr, None, TODAY).await,
            Err(ScanError::Ocr(OcrError::Recognition(_)))
        ));
        assert!(matches!(
            scan(b"testo", &ocr, None, TODAY).await,
            Err(ScanError::Image(ImageError::UnsupportedFormat))
        ));
    }
}
