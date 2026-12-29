//! Ricevute: elenco, sincronizzazione, apertura.

use std::{fs, path::PathBuf};

use alloggiati_app::{App, SyncStatus, today_in_rome};
use alloggiati_store::ReceiptState;
use jiff::{Timestamp, civil::Date};
use serde::Serialize;
use tauri::{AppHandle, Runtime, State, ipc::Response};

use crate::{
    backend::Backend,
    background::{self, AccountSync, BackgroundReport},
    error::{UiError, UiResult},
};

/// Ricevuta di un giorno.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    account_id: i64,
    date: Date,
    state: ReceiptState,
    updated_at: Timestamp,
    /// Il PDF è dove dovrebbe essere: si può aprire.
    available: bool,
}

/// Dalla più recente. I giorni mai richiesti non compaiono.
#[tauri::command]
pub async fn list_receipts(backend: State<'_, Backend>, account_id: i64) -> UiResult<Vec<Receipt>> {
    backend
        .blocking(move |app| {
            let mut rows = app.store().receipts(account_id)?;
            rows.sort_by_key(|row| std::cmp::Reverse(row.date));
            Ok(rows
                .into_iter()
                .map(|row| Receipt {
                    account_id: row.account_id,
                    date: row.date,
                    state: row.state,
                    updated_at: row.updated_at,
                    available: row.state == ReceiptState::Downloaded
                        && row.path.is_some_and(|p| p.is_file()),
                })
                .collect())
        })
        .await
}

/// Scarica subito le ricevute mancanti, di un account o di tutti.
#[tauri::command]
pub async fn sync_now<R: Runtime>(
    handle: AppHandle<R>,
    backend: State<'_, Backend>,
    account_id: Option<i64>,
) -> UiResult<Vec<AccountSync>> {
    let app = backend.app()?;
    let _syncing = backend.sync.lock().await;
    let syncs = match account_id {
        None => background::sync_all(app).await,
        Some(id) => {
            let today = today_in_rome().map_err(alloggiati_app::AppError::from)?;
            vec![AccountSync::new(id, app.sync_receipts(id, today).await)]
        }
    };
    background::announce(
        &handle,
        &BackgroundReport {
            syncs: syncs.clone(),
            ..BackgroundReport::default()
        },
    );
    Ok(syncs)
}

#[tauri::command]
pub async fn sync_status(backend: State<'_, Backend>, account_id: i64) -> UiResult<SyncStatus> {
    backend
        .blocking(move |app| Ok(app.sync_status(account_id)?))
        .await
}

/// Il percorso viene sempre dall'archivio, mai dall'interfaccia.
fn receipt_file(app: &App, account_id: i64, date: Date) -> UiResult<PathBuf> {
    app.store()
        .receipts(account_id)?
        .into_iter()
        .find(|row| row.date == date && row.state == ReceiptState::Downloaded)
        .and_then(|row| row.path)
        .filter(|path| path.is_file())
        .ok_or_else(|| {
            UiError::new(
                "notFound",
                "Il PDF della ricevuta non c'è più: sincronizza per scaricarlo di nuovo",
            )
        })
}

/// Apre il PDF con il programma predefinito (solo computer).
#[tauri::command]
pub async fn open_receipt<R: Runtime>(
    handle: AppHandle<R>,
    backend: State<'_, Backend>,
    account_id: i64,
    date: Date,
) -> UiResult<()> {
    backend
        .blocking(move |app| open(&handle, receipt_file(app, account_id, date)?))
        .await
}

/// Contenuto del PDF, per mostrarlo nell'interfaccia sul telefono.
#[tauri::command]
pub async fn read_receipt(
    backend: State<'_, Backend>,
    account_id: i64,
    date: Date,
) -> UiResult<Response> {
    backend
        .blocking(move |app| {
            fs::read(receipt_file(app, account_id, date)?)
                .map(Response::new)
                .map_err(|error| UiError::new("io", format!("PDF non leggibile: {error}")))
        })
        .await
}

/// Apre la cartella delle ricevute (solo computer).
#[tauri::command]
pub async fn open_receipts_dir<R: Runtime>(
    handle: AppHandle<R>,
    backend: State<'_, Backend>,
) -> UiResult<()> {
    backend
        .blocking(move |app| {
            let dir = app.receipts_dir()?;
            // Prima della prima ricevuta non esiste ancora.
            fs::create_dir_all(&dir).map_err(|error| {
                UiError::new("io", format!("Cartella non accessibile: {error}"))
            })?;
            open(&handle, dir)
        })
        .await
}

#[cfg(desktop)]
fn open<R: Runtime>(handle: &AppHandle<R>, path: PathBuf) -> UiResult<()> {
    use tauri_plugin_opener::OpenerExt;

    handle
        .opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|error| UiError::new("io", format!("Apertura non riuscita: {error}")))
}

/// I file privati dell'app non si possono passare ad altre app senza un FileProvider.
#[cfg(mobile)]
fn open<R: Runtime>(_handle: &AppHandle<R>, _path: PathBuf) -> UiResult<()> {
    Err(UiError::unsupported())
}
