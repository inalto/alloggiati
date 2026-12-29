//! Errori e codici di uscita.

use std::{io, path::PathBuf, process::ExitCode};

use alloggiati_app::AppError;
use alloggiati_docscan::{OcrError, ScanError};

pub type Result<T> = std::result::Result<T, CliError>;

/// Codice di uscita, in ordine di gravità: con più account vale il più alto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Exit {
    Ok = 0,
    /// Non riuscito o incompleto: si può riprovare.
    Failure = 1,
    /// Credenziali da correggere: riprovare non serve.
    Credentials = 2,
    /// Argomenti non validi. Non il 2 predefinito di clap, già usato per le credenziali.
    Usage = 64,
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> Self {
        Self::from(exit as u8)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error(transparent)]
    App(#[from] AppError),
    #[error("impossibile leggere {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("impossibile leggere {what} dal terminale ({source}): imposta la variabile {variable}")]
    Prompt {
        what: &'static str,
        variable: &'static str,
        source: io::Error,
    },
    #[error("{0}")]
    Invalid(String),
    #[error(
        "modelli OCR mancanti in {}: ripeti il comando con --download-models (circa 12 MB)",
        .0.display()
    )]
    ModelsMissing(PathBuf),
    #[error(transparent)]
    Ocr(#[from] OcrError),
    #[error(transparent)]
    Scan(#[from] ScanError),
    #[error("impossibile preparare l'output: {0}")]
    Json(#[from] serde_json::Error),
    #[error("impossibile scrivere l'output: {0}")]
    Output(#[from] io::Error),
}

impl CliError {
    pub fn exit(&self) -> Exit {
        match self {
            Self::App(error) => app_exit(error),
            // Chi legge ha chiuso prima, es. `alloggiati tables search ... | head`.
            Self::Output(e) if e.kind() == io::ErrorKind::BrokenPipe => Exit::Ok,
            _ => Exit::Failure,
        }
    }
}

pub fn app_exit(error: &AppError) -> Exit {
    if error.needs_credentials() {
        Exit::Credentials
    } else {
        Exit::Failure
    }
}
