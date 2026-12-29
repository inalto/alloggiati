//! Attività periodiche: ricevute da scaricare e promemoria.

use alloggiati_app::{Reminder, SyncReport, today_in_rome};
use jiff::ZonedDateTime;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::{
    backend::Backend,
    error::{UiError, UiResult},
};

/// Inviato dopo ogni sincronizzazione e quando partono nuovi promemoria.
pub const UPDATED_EVENT: &str = "background-updated";

/// Esito della sincronizzazione di un account: `report` oppure `error`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSync {
    /// 0 se non è leggibile nemmeno l'elenco degli account.
    pub account_id: i64,
    pub report: Option<SyncReport>,
    pub error: Option<UiError>,
}

impl AccountSync {
    pub fn new(account_id: i64, result: alloggiati_app::Result<SyncReport>) -> Self {
        let (report, error) = match result {
            Ok(report) => (Some(report), None),
            Err(error) => (None, Some(error.into())),
        };
        Self {
            account_id,
            report,
            error,
        }
    }
}

/// Cosa è successo in un giro di attività periodiche.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundReport {
    /// Vuoto se la sincronizzazione non era prevista.
    pub syncs: Vec<AccountSync>,
    /// Promemoria notificati ora: ciascuno al massimo una volta al giorno.
    pub reminders: Vec<Reminder>,
    /// Arrivi di cui sono stati cancellati ora i dati degli ospiti.
    pub purged: usize,
}

/// Sincronizza se è ora, cancella i dati scaduti e notifica i promemoria. Se un giro
/// è già in corso non fa nulla.
pub async fn run_due<R: Runtime>(handle: &AppHandle<R>) -> UiResult<BackgroundReport> {
    let backend = handle.state::<Backend>();
    let app = backend.app()?.clone();
    let Ok(_running) = backend.due_tasks.try_lock() else {
        return Ok(BackgroundReport::default());
    };
    let mut report = BackgroundReport::default();
    {
        // Prima il lock, poi la domanda: una sincronizzazione a mano appena finita basta.
        let _syncing = backend.sync.lock().await;
        if backend
            .blocking(|app| Ok(app.sync_due(ZonedDateTime::now())))
            .await?
        {
            report.syncs = sync_all(&app).await;
        }
    }
    // Anche se la sincronizzazione è disattivata, sospesa o non riuscita.
    let purged = match today_in_rome() {
        Ok(today) => app.purge_guests(today).await,
        Err(error) => Err(error.into()),
    };
    match purged {
        Ok(purged) => report.purged = purged,
        Err(error) => tracing::warn!(kind = error.kind(), "dati scaduti non cancellati"),
    }
    // Dopo la sincronizzazione: una ricevuta appena arrivata non va segnalata come mancante.
    let reminders = app.notify_reminders(ZonedDateTime::now()).await;
    if let Ok(reminders) = &reminders {
        report.reminders.clone_from(reminders);
    }
    if !report.syncs.is_empty() || !report.reminders.is_empty() || report.purged > 0 {
        announce(handle, &report);
    }
    reminders?;
    Ok(report)
}

/// Chi chiama tiene preso [`Backend::sync`].
pub async fn sync_all(app: &alloggiati_app::App) -> Vec<AccountSync> {
    app.sync_all()
        .await
        .into_iter()
        .map(|(id, result)| AccountSync::new(id, result))
        .collect()
}

pub fn announce<R: Runtime>(handle: &AppHandle<R>, report: &BackgroundReport) {
    if let Err(error) = handle.emit(UPDATED_EVENT, report) {
        tracing::warn!(%error, "interfaccia non avvisata");
    }
}
