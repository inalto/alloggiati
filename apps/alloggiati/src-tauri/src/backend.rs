//! Stato condiviso dai comandi.

use std::sync::Arc;

use alloggiati_api::Client;
use alloggiati_app::{App, AppError, Notifier};
use alloggiati_docscan::OcrsEngine;
use alloggiati_store::{Store, secrets};
use tauri::{AppHandle, Manager, Runtime};
use tokio::sync::{Mutex, RwLock};

use crate::{
    error::{UiError, UiResult},
    notifier::TauriNotifier,
};

/// Se l'archivio o il portachiavi non si aprono l'app parte lo stesso: ogni
/// comando restituisce quell'errore e l'interfaccia può mostrarlo.
pub struct Backend {
    app: UiResult<App>,
    /// Caricato alla prima scansione e poi riusato.
    engine: Mutex<Option<OcrsEngine>>,
    /// Un solo scaricamento dei modelli alla volta.
    pub download: Mutex<()>,
    /// Un solo giro di attività periodiche alla volta.
    pub due_tasks: Mutex<()>,
    /// Una sola sincronizzazione alla volta fra attività periodiche, interfaccia e menu.
    pub sync: Mutex<()>,
    /// Rende atomico il leggi-modifica-scrivi delle impostazioni.
    pub settings: Mutex<()>,
    /// In lettura durante un invio; in scrittura mentre l'aggiornamento chiude l'app.
    pub submissions: RwLock<()>,
    /// Un solo aggiornamento dell'app alla volta.
    #[cfg(desktop)]
    pub update: Mutex<()>,
}

impl Backend {
    pub fn new(app: UiResult<App>) -> Self {
        Self {
            app,
            engine: Mutex::default(),
            download: Mutex::default(),
            due_tasks: Mutex::default(),
            sync: Mutex::default(),
            settings: Mutex::default(),
            submissions: RwLock::default(),
            #[cfg(desktop)]
            update: Mutex::default(),
        }
    }

    pub fn open<R: Runtime>(handle: &AppHandle<R>) -> Self {
        let app = open_app(handle);
        if let Err(error) = &app {
            tracing::error!(
                kind = error.kind,
                message = error.message,
                "avvio incompleto"
            );
        }
        Self::new(app)
    }

    pub fn app(&self) -> UiResult<&App> {
        self.app.as_ref().map_err(Clone::clone)
    }

    /// Esegue un'operazione bloccante (SQLite, file) fuori dal runtime asincrono.
    pub async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&App) -> UiResult<T> + Send + 'static,
    ) -> UiResult<T> {
        let app = self.app()?.clone();
        blocking(move || work(&app)).await
    }

    /// Motore OCR, caricato dai modelli scaricati.
    pub async fn engine(&self) -> UiResult<OcrsEngine> {
        let mut engine = self.engine.lock().await;
        if let Some(engine) = &*engine {
            return Ok(engine.clone());
        }
        let loaded = self
            .blocking(|app| Ok(OcrsEngine::load(&app.ocr_models_dir())?))
            .await?;
        Ok(engine.insert(loaded).clone())
    }

    /// Dimentica il motore, quando cambiano i modelli su disco.
    pub async fn reset_engine(&self) {
        *self.engine.lock().await = None;
    }
}

pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> UiResult<T> + Send + 'static,
) -> UiResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| UiError::interrupted())?
}

/// Usa `app_data_dir()`, che coincide con la cartella predefinita della riga di
/// comando (cartella dati dell'utente + identificatore): archivio, ricevute e
/// modelli sono gli stessi. Un test qui sotto lo verifica.
fn open_app<R: Runtime>(handle: &AppHandle<R>) -> UiResult<App> {
    let data_dir = handle
        .path()
        .app_data_dir()
        .map_err(|error| UiError::new("io", format!("Cartella dei dati non trovata: {error}")))?;
    let store = Store::open(&data_dir)?;
    #[cfg(target_os = "ios")]
    exclude_from_backup(&data_dir)?;
    let secrets = secrets::platform_store().map_err(AppError::from)?;
    let client = Client::new().map_err(AppError::from)?;
    let notifier: Arc<dyn Notifier> = Arc::new(TauriNotifier(handle.clone()));
    Ok(App::new(store, secrets, client, notifier, data_dir))
}

/// Dati degli ospiti e ricevute non devono finire nei backup di iCloud o del computer.
#[cfg(target_os = "ios")]
fn exclude_from_backup(dir: &std::path::Path) -> UiResult<()> {
    use objc2_foundation::{NSNumber, NSString, NSURL, NSURLIsExcludedFromBackupKey};

    let failed = || UiError::new("io", "Impossibile escludere i dati dal backup.");
    let path = NSString::from_str(dir.to_str().ok_or_else(failed)?);
    let url = NSURL::fileURLWithPath_isDirectory(&path, true);
    let yes = NSNumber::new_bool(true);
    // SAFETY: la chiave è una costante di Foundation e vuole un NSNumber booleano.
    unsafe { url.setResourceValue_forKey_error(Some(&yes), NSURLIsExcludedFromBackupKey) }
        .map_err(|_| failed())
}

#[cfg(test)]
mod tests {
    use alloggiati_store::secrets::SERVICE;

    /// La riga di comando usa `BaseDirs::data_dir()/SERVICE`.
    #[test]
    fn identifier_matches_the_command_line_folder() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], SERVICE);
    }

    #[cfg(windows)]
    #[test]
    fn data_dir_is_in_roaming_app_data() {
        use tauri::Manager;
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().identifier = SERVICE.into();
        let app = tauri::test::mock_builder().build(context).unwrap();
        let expected = std::path::Path::new(&std::env::var_os("APPDATA").unwrap()).join(SERVICE);
        assert_eq!(app.path().app_data_dir().unwrap(), expected);
    }
}
