//! Aggiornamento dell'app. Sul telefono ci pensano gli store.

use tauri::{AppHandle, Runtime};

#[cfg(mobile)]
use crate::error::UiError;
#[cfg(desktop)]
use crate::updates::{self, UpdateInfo};
use crate::{commands::system::open_page, error::UiResult};

const DOWNLOADS_URL: &str = "https://github.com/inalto/alloggiati/releases/latest";

/// Versione più recente di quella in uso, o `null`.
#[cfg(desktop)]
#[tauri::command]
pub async fn update_check<R: Runtime>(handle: AppHandle<R>) -> UiResult<Option<UpdateInfo>> {
    updates::check(&handle).await
}

#[cfg(mobile)]
#[tauri::command]
pub async fn update_check() -> UiResult<Option<()>> {
    Ok(None)
}

/// Scarica, inviando eventi `update-progress`, installa e riavvia l'app.
#[cfg(desktop)]
#[tauri::command]
pub async fn update_install<R: Runtime>(handle: AppHandle<R>) -> UiResult<()> {
    updates::install(&handle).await
}

#[cfg(mobile)]
#[tauri::command]
pub async fn update_install() -> UiResult<()> {
    Err(UiError::unsupported())
}

/// Apre la pagina dell'ultima versione nel browser. L'indirizzo è fisso.
#[tauri::command]
pub async fn open_downloads<R: Runtime>(handle: AppHandle<R>) -> UiResult<()> {
    open_page(
        handle,
        DOWNLOADS_URL,
        "Browser non disponibile: apri la pagina dei download a mano",
    )
    .await
}
