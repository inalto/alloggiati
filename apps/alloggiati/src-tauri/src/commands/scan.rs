//! Lettura dei documenti e modelli OCR. Le foto restano sempre in memoria.

use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

use alloggiati_app::{AppError, GuestDraft, today_in_rome};
use alloggiati_docscan::{
    MODELS_ATTRIBUTION, OcrEngine, OcrError, OllamaVlm, VlmError, ensure_models, models_present,
    scan,
};
use async_trait::async_trait;
use serde::Serialize;
use serde_json::Value;
use tauri::{
    AppHandle, Emitter, Runtime, State,
    ipc::{InvokeBody, Request},
};

use crate::{
    backend::{Backend, blocking},
    captures,
    commands::settings::cloud_model,
    error::{UiError, UiResult},
};

pub const PROGRESS_EVENT: &str = "ocr-models-progress";
const PROGRESS_INTERVAL: Duration = Duration::from_millis(150);
const MAX_IMAGE_BYTES: usize = 40 * 1024 * 1024;

/// Per chi usa solo Ollama: nessun testo, tutti i campi li propone il modello.
struct NoOcr;

#[async_trait]
impl OcrEngine for NoOcr {
    async fn recognize(&self, _image: &[u8]) -> Result<String, OcrError> {
        Ok(String::new())
    }

    fn name(&self) -> &'static str {
        "nessuno"
    }
}

/// Elimina le foto scattate dall'interfaccia con la fotocamera.
///
/// Su Android la WebView le fa scrivere in chiaro nella cartella Pictures dell'app e
/// non le cancella mai. Va chiamato appena la foto è in memoria, o se lo scatto viene
/// annullato; [`crate::start`] recupera ciò che resta dopo una chiusura improvvisa.
/// Altrove non ci sono file e non fa nulla.
#[tauri::command]
pub async fn discard_captures<R: Runtime>(handle: AppHandle<R>) -> UiResult<()> {
    blocking(move || captures::discard(&handle)).await
}

/// Il corpo della richiesta è l'immagine (JPEG, PNG o WebP), non un oggetto JSON.
#[tauri::command]
pub async fn scan_document(
    backend: State<'_, Backend>,
    request: Request<'_>,
) -> UiResult<GuestDraft> {
    let image = image_bytes(request.body())?;
    let settings = backend.blocking(|app| Ok(app.store().settings()?)).await?;
    let vlm = settings
        .ollama_enabled
        .then(|| OllamaVlm::new(settings.ollama_url, settings.ollama_model));
    let engine: Box<dyn OcrEngine> = if settings.ocr_enabled {
        Box::new(backend.engine().await?)
    } else if vlm.is_some() {
        Box::new(NoOcr)
    } else {
        return Err(UiError::new(
            "ocrDisabled",
            "La lettura dei documenti è disattivata nelle impostazioni",
        ));
    };
    let today = today_in_rome().map_err(AppError::from)?;
    let document = scan(&image, engine.as_ref(), vlm.as_ref(), today).await?;
    backend
        .blocking(move |app| Ok(app.map_scan(&document, today)))
        .await
}

/// Su Android Tauri non può passare byte grezzi e li converte in una lista di numeri.
fn image_bytes(body: &InvokeBody) -> UiResult<Vec<u8>> {
    let bytes = match body {
        InvokeBody::Raw(bytes) => Some(bytes.clone()),
        InvokeBody::Json(Value::Array(items)) => items
            .iter()
            .map(|n| n.as_u64().and_then(|n| u8::try_from(n).ok()))
            .collect(),
        InvokeBody::Json(_) => None,
    };
    let bytes = bytes
        .filter(|b| !b.is_empty())
        .ok_or_else(|| UiError::new("image", "Immagine non ricevuta: riprova"))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(UiError::new("image", "Immagine troppo grande"));
    }
    Ok(bytes)
}

/// Situazione dei modelli OCR.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrStatus {
    models_present: bool,
    downloading: bool,
    models_dir: PathBuf,
    /// Attribuzione richiesta dalla licenza, da mostrare vicino al pulsante.
    attribution: &'static str,
}

#[tauri::command]
pub async fn ocr_status(backend: State<'_, Backend>) -> UiResult<OcrStatus> {
    let downloading = backend.download.try_lock().is_err();
    backend
        .blocking(move |app| {
            let models_dir = app.ocr_models_dir();
            Ok(OcrStatus {
                models_present: models_present(&models_dir),
                downloading,
                models_dir,
                attribution: MODELS_ATTRIBUTION,
            })
        })
        .await
}

/// Scarica i modelli mancanti (circa 12 MB) inviando eventi `ocr-models-progress`.
#[tauri::command]
pub async fn download_ocr_models<R: Runtime>(
    handle: AppHandle<R>,
    backend: State<'_, Backend>,
) -> UiResult<()> {
    let _downloading = lock_download(&backend)?;
    let dir = backend.app()?.ocr_models_dir();
    let mut last: Option<Instant> = None;
    ensure_models(&dir, |progress| {
        let finished = progress.total == Some(progress.downloaded);
        if finished || last.is_none_or(|t| t.elapsed() >= PROGRESS_INTERVAL) {
            last = Some(Instant::now());
            // Un avanzamento perso non deve fermare lo scaricamento.
            let _ = handle.emit(PROGRESS_EVENT, &progress);
        }
    })
    .await?;
    backend.reset_engine().await;
    Ok(())
}

/// Elimina i modelli: serve anche quando un file è danneggiato.
#[tauri::command]
pub async fn delete_ocr_models(backend: State<'_, Backend>) -> UiResult<()> {
    let _downloading = lock_download(&backend)?;
    backend.reset_engine().await;
    backend
        .blocking(|app| {
            let failed = |error: std::io::Error| {
                UiError::new("io", format!("Modelli non eliminati: {error}"))
            };
            let dir = app.ocr_models_dir();
            if !dir.is_dir() {
                return Ok(());
            }
            for entry in fs::read_dir(dir).map_err(failed)? {
                let path = entry.map_err(failed)?.path();
                if path.extension().is_some_and(|e| e == "onnx") {
                    fs::remove_file(path).map_err(failed)?;
                }
            }
            Ok(())
        })
        .await
}

fn lock_download<'a>(backend: &'a Backend) -> UiResult<tokio::sync::MutexGuard<'a, ()>> {
    backend
        .download
        .try_lock()
        .map_err(|_| UiError::new("busy", "I modelli sono già in fase di scaricamento"))
}

/// Vero se il server risponde e ha il modello; un modello cloud è un errore. Gli
/// argomenti permettono di provare valori non ancora salvati.
#[tauri::command]
pub async fn ollama_available(url: String, model: String) -> UiResult<bool> {
    match OllamaVlm::new(url.trim(), model.trim()).check().await {
        Ok(()) => Ok(true),
        Err(VlmError::CloudModel) => Err(cloud_model()),
        Err(_) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_raw_bytes_and_android_number_lists() {
        assert_eq!(image_bytes(&InvokeBody::Raw(vec![1, 2])).unwrap(), [1, 2]);
        assert_eq!(
            image_bytes(&InvokeBody::Json(json!([0, 255]))).unwrap(),
            [0, 255]
        );
        for body in [
            json!([256]),
            json!(["1"]),
            json!([]),
            json!({}),
            json!(null),
        ] {
            assert_eq!(
                image_bytes(&InvokeBody::Json(body)).unwrap_err().kind,
                "image"
            );
        }
    }
}
