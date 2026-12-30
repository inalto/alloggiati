//! Informazioni generali, promemoria, registro, notifiche.

use std::path::PathBuf;

use alloggiati_app::{AppError, Reminder, today_in_rome};
use alloggiati_store::Event;
use jiff::{ZonedDateTime, civil::Date};
use serde::Serialize;
use tauri::{AppHandle, Runtime, State};

use crate::{
    backend::{Backend, blocking},
    background::{self, BackgroundReport},
    error::{UiError, UiResult},
    notifier,
};

const DEFAULT_EVENTS: u32 = 100;
const PORTAL_URL: &str = "https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/";

/// Dati utili all'avvio dell'interfaccia. Questo comando non fallisce per
/// problemi di archivio o portachiavi: li riporta in `startup_error`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    /// `windows`, `macos`, `linux`, `android` o `ios`.
    platform: &'static str,
    mobile: bool,
    /// Oggi in Italia: da usare per "oggi" e "ieri" al posto dell'ora del dispositivo.
    today: Date,
    data_dir: Option<PathBuf>,
    receipts_dir: Option<PathBuf>,
    startup_error: Option<UiError>,
}

#[tauri::command]
pub async fn app_info<R: Runtime>(
    handle: AppHandle<R>,
    backend: State<'_, Backend>,
) -> UiResult<AppInfo> {
    let dirs = backend
        .blocking(|app| Ok((app.data_dir().to_owned(), app.receipts_dir()?)))
        .await;
    let (data_dir, receipts_dir, startup_error) = match dirs {
        Ok((data, receipts)) => (Some(data), Some(receipts), None),
        Err(error) => (None, None, Some(error)),
    };
    Ok(AppInfo {
        version: handle.package_info().version.to_string(),
        platform: std::env::consts::OS,
        mobile: cfg!(mobile),
        today: today_in_rome().map_err(AppError::from)?,
        data_dir,
        receipts_dir,
        startup_error,
    })
}

/// Apre il portale nel browser dell'utente. L'indirizzo è fisso: l'interfaccia non può
/// far aprire altro.
#[tauri::command]
pub async fn open_portal<R: Runtime>(handle: AppHandle<R>) -> UiResult<()> {
    open_page(
        handle,
        PORTAL_URL,
        "Browser non disponibile: apri il portale a mano",
    )
    .await
}

/// Solo indirizzi scritti nel codice.
pub async fn open_page<R: Runtime>(
    handle: AppHandle<R>,
    url: &'static str,
    unavailable: &'static str,
) -> UiResult<()> {
    use tauri_plugin_opener::OpenerExt;

    blocking(move || {
        handle
            .opener()
            .open_url(url, None::<&str>)
            .map_err(|_| UiError::new("io", unavailable))
    })
    .await
}

/// Promemoria attivi, dai più urgenti. Non li notifica.
#[tauri::command]
pub async fn list_reminders(backend: State<'_, Backend>) -> UiResult<Vec<Reminder>> {
    backend
        .blocking(|app| Ok(app.pending_reminders(ZonedDateTime::now())))
        .await
}

/// Registro attività, dalla voce più recente.
#[tauri::command]
pub async fn list_events(backend: State<'_, Backend>, limit: Option<u32>) -> UiResult<Vec<Event>> {
    backend
        .blocking(move |app| Ok(app.store().events(limit.unwrap_or(DEFAULT_EVENTS))?))
        .await
}

/// Sul telefono va chiamato all'avvio e al ritorno in primo piano; sul computer
/// ci pensa già l'app ogni 15 minuti, e chiamarlo in più non ha effetti.
#[tauri::command]
pub async fn run_due_tasks<R: Runtime>(handle: AppHandle<R>) -> UiResult<BackgroundReport> {
    background::run_due(&handle).await
}

#[tauri::command]
pub async fn notifications_permitted<R: Runtime>(handle: AppHandle<R>) -> UiResult<bool> {
    blocking(move || notifier::is_permitted(&handle).map_err(notification_error)).await
}

/// Chiede il permesso (Android 13+, iOS); sul computer è sempre concesso.
#[tauri::command]
pub async fn request_notifications<R: Runtime>(handle: AppHandle<R>) -> UiResult<bool> {
    blocking(move || notifier::request_permission(&handle).map_err(notification_error)).await
}

fn notification_error(error: tauri_plugin_notification::Error) -> UiError {
    UiError::new("internal", format!("Notifiche non disponibili: {error}"))
}
