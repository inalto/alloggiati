//! Errore restituito all'interfaccia: `{ kind, message, issues }`.

use alloggiati_app::{AppError, GuestIssue, NotifyError};
use alloggiati_docscan::{OcrError, ScanError};
use alloggiati_store::StoreError;
use serde::Serialize;

pub type UiResult<T> = Result<T, UiError>;

/// Le categorie di [`AppError::kind`] più quelle dei soli comandi:
/// `modelsMissing`, `ocrDisabled`, `ocr`, `image`, `busy`, `unsupported`, `update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiError {
    pub kind: &'static str,
    pub message: String,
    /// Campi da correggere, solo per `validation`.
    pub issues: Vec<GuestIssue>,
}

impl UiError {
    pub fn new(kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            issues: Vec::new(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("invalid", message)
    }

    /// Funzioni che esistono solo sul computer.
    #[cfg(mobile)]
    pub fn unsupported() -> Self {
        Self::new(
            "unsupported",
            "Funzione non disponibile su questo dispositivo",
        )
    }

    pub fn interrupted() -> Self {
        AppError::Interrupted.into()
    }
}

impl From<AppError> for UiError {
    fn from(error: AppError) -> Self {
        let (kind, message) = (error.kind(), error.to_string());
        let issues = match error {
            AppError::Validation { issues } => issues,
            _ => Vec::new(),
        };
        Self {
            kind,
            message,
            issues,
        }
    }
}

impl From<StoreError> for UiError {
    fn from(error: StoreError) -> Self {
        AppError::from(error).into()
    }
}

impl From<NotifyError> for UiError {
    fn from(error: NotifyError) -> Self {
        Self::invalid(format!("Notifiche ntfy: {error}"))
    }
}

impl From<OcrError> for UiError {
    fn from(error: OcrError) -> Self {
        let kind = match &error {
            OcrError::ModelsMissing => "modelsMissing",
            OcrError::Download(_) => "network",
            OcrError::Io(_) => "io",
            OcrError::Image(_) => "image",
            OcrError::ModelLoad(_) | OcrError::Recognition(_) => "ocr",
        };
        Self::new(kind, capitalized(&error.to_string()))
    }
}

impl From<ScanError> for UiError {
    fn from(error: ScanError) -> Self {
        match error {
            ScanError::Ocr(error) => error.into(),
            ScanError::Image(error) => Self::new("image", capitalized(&error.to_string())),
            ScanError::Interrupted => Self::interrupted(),
        }
    }
}

/// I messaggi di docscan iniziano in minuscolo perché di solito vengono composti.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_kind_message_and_issues() {
        let issue = GuestIssue {
            index: Some(0),
            field: None,
            message: "x".into(),
        };
        let error = UiError::from(AppError::Validation {
            issues: vec![issue.clone()],
        });
        assert_eq!(
            (error.kind, &error.issues[..]),
            ("validation", &[issue][..])
        );
        let error = UiError::from(ScanError::Ocr(OcrError::ModelsMissing));
        assert_eq!(
            serde_json::to_value(error).unwrap(),
            serde_json::json!({
                "kind": "modelsMissing",
                "message": "Modelli OCR mancanti: scaricali dalle impostazioni",
                "issues": [],
            })
        );
    }
}
