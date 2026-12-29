//! Estrazione locale dei dati da documenti d'identità.
//!
//! La parte deterministica (MRZ ICAO 9303, codice fiscale, etichette) non fa I/O;
//! i motori OCR e VLM sono dietro le feature `ocrs` e `ollama`.
//! Le immagini restano sempre in memoria: non vengono mai scritte su disco.

#![forbid(unsafe_code)]

mod confusion;
mod extract;
pub mod fiscal_code;
mod imaging;
mod labels;
pub mod mrz;
#[cfg(feature = "ocrs")]
mod ocrs_engine;
#[cfg(feature = "ollama")]
mod ollama;
mod scan;
mod types;

pub use extract::extract_from_text;
pub use imaging::ImageError;
#[cfg(feature = "ocrs")]
pub use ocrs_engine::{
    DETECTION_MODEL_URL, DownloadProgress, MODELS_ATTRIBUTION, OcrsEngine, RECOGNITION_MODEL_URL,
    ensure_models, models_present,
};
#[cfg(feature = "ollama")]
pub use ollama::{OllamaVlm, VlmError, VlmExtraction, is_cloud_model};
pub use scan::{OcrEngine, OcrError, ScanError, scan};
pub use types::{Confidence, DocKind, Field, ScannedDocument, SexGuess, Source};

/// Senza la feature `ollama` il tipo non è istanziabile: a [`scan`] si può passare solo `None`.
#[cfg(not(feature = "ollama"))]
#[derive(Debug)]
pub enum OllamaVlm {}
