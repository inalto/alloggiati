//! Impostazioni e avvio automatico.

use alloggiati_app::NtfyNotifier;
use alloggiati_docscan::is_cloud_model;
use alloggiati_store::Settings;
#[cfg(desktop)]
use tauri::{AppHandle, Runtime};
use tauri::{State, Url};

use crate::{
    backend::Backend,
    error::{UiError, UiResult},
};

#[tauri::command]
pub async fn get_settings(backend: State<'_, Backend>) -> UiResult<Settings> {
    backend.blocking(|app| Ok(app.store().settings()?)).await
}

/// Controlla, salva e restituisce le impostazioni ripulite.
///
/// `receipts_dir` si cambia solo con [`pick_receipts_dir`] e [`reset_receipts_dir`]:
/// il valore ricevuto dall'interfaccia viene ignorato.
#[tauri::command]
pub async fn save_settings(backend: State<'_, Backend>, settings: Settings) -> UiResult<Settings> {
    let mut settings = normalized(settings)?;
    update_settings(&backend, move |stored| {
        settings.receipts_dir = stored.receipts_dir.filter(|_| cfg!(desktop));
        settings
    })
    .await
}

/// Legge, modifica e salva le impostazioni senza intrecciarsi con altre modifiche.
async fn update_settings(
    backend: &Backend,
    change: impl FnOnce(Settings) -> Settings + Send + 'static,
) -> UiResult<Settings> {
    let _saving = backend.settings.lock().await;
    backend
        .blocking(move |app| {
            let settings = change(app.store().settings()?);
            app.store().save_settings(&settings)?;
            Ok(settings)
        })
        .await
}

fn normalized(mut settings: Settings) -> UiResult<Settings> {
    let defaults = Settings::default();
    let clean = |text: &str, default: String| match text.trim() {
        "" => default,
        text => text.to_owned(),
    };
    settings.ntfy_topic = settings
        .ntfy_topic
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty());
    settings.ntfy_server = clean(&settings.ntfy_server, defaults.ntfy_server);
    NtfyNotifier::from_settings(&settings).transpose()?;
    settings.ollama_url = clean(&settings.ollama_url, defaults.ollama_url);
    settings.ollama_model = clean(&settings.ollama_model, defaults.ollama_model);
    if !Url::parse(&settings.ollama_url).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
        return Err(UiError::invalid(
            "L'indirizzo di Ollama deve iniziare con http:// o https://",
        ));
    }
    if is_cloud_model(&settings.ollama_model) {
        return Err(cloud_model());
    }
    Ok(settings)
}

pub fn cloud_model() -> UiError {
    UiError::invalid(
        "I modelli cloud di Ollama inviano le foto a un servizio esterno: scegli un modello locale",
    )
}

/// Fa scegliere la cartella delle ricevute e la salva; `null` se l'utente annulla.
#[cfg(desktop)]
#[tauri::command]
pub async fn pick_receipts_dir<R: Runtime>(
    app: AppHandle<R>,
    backend: State<'_, Backend>,
) -> UiResult<Option<Settings>> {
    use tauri_plugin_dialog::DialogExt;

    let picked = backend
        .blocking(move |core| {
            let mut dialog = app
                .dialog()
                .file()
                .set_title("Cartella delle ricevute")
                .set_can_create_directories(true);
            let current = core.receipts_dir()?;
            if current.is_dir() {
                dialog = dialog.set_directory(current);
            }
            dialog
                .blocking_pick_folder()
                .map(|path| {
                    path.into_path()
                        .map_err(|_| UiError::invalid("Cartella non utilizzabile"))
                })
                .transpose()
        })
        .await?;
    let Some(dir) = picked else { return Ok(None) };
    update_settings(&backend, |mut settings| {
        settings.receipts_dir = Some(dir);
        settings
    })
    .await
    .map(Some)
}

/// Torna alla cartella predefinita, dentro quella dei dati.
#[tauri::command]
pub async fn reset_receipts_dir(backend: State<'_, Backend>) -> UiResult<Settings> {
    update_settings(&backend, |mut settings| {
        settings.receipts_dir = None;
        settings
    })
    .await
}

#[cfg(mobile)]
#[tauri::command]
pub async fn pick_receipts_dir() -> UiResult<Option<Settings>> {
    Err(UiError::unsupported())
}

#[cfg(desktop)]
#[tauri::command]
pub async fn get_autostart<R: Runtime>(app: AppHandle<R>) -> UiResult<bool> {
    use tauri_plugin_autostart::ManagerExt;

    crate::backend::blocking(move || app.autolaunch().is_enabled().map_err(autostart_error)).await
}

/// Sul telefono l'avvio automatico non esiste.
#[cfg(mobile)]
#[tauri::command]
pub async fn get_autostart() -> UiResult<bool> {
    Ok(false)
}

#[cfg(desktop)]
#[tauri::command]
pub async fn set_autostart<R: Runtime>(app: AppHandle<R>, enabled: bool) -> UiResult<()> {
    use tauri_plugin_autostart::ManagerExt;

    crate::backend::blocking(move || {
        let autostart = app.autolaunch();
        // Disattivarlo quando non è attivo è un errore su alcuni sistemi.
        if autostart.is_enabled().map_err(autostart_error)? == enabled {
            return Ok(());
        }
        if enabled {
            autostart.enable()
        } else {
            autostart.disable()
        }
        .map_err(autostart_error)
    })
    .await
}

#[cfg(mobile)]
#[tauri::command]
pub async fn set_autostart(enabled: bool) -> UiResult<()> {
    if enabled {
        Err(UiError::unsupported())
    } else {
        Ok(())
    }
}

#[cfg(desktop)]
fn autostart_error(error: tauri_plugin_autostart::Error) -> UiError {
    UiError::new("io", format!("Avvio automatico non modificabile: {error}"))
}
