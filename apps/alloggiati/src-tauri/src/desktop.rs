//! Solo computer: area di notifica, finestra nascosta, attività periodiche.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use tauri::{
    AppHandle, Manager, Runtime, Window, WindowEvent,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::{
    backend::Backend,
    background::{self, AccountSync, BackgroundReport},
    notifier, updates,
};

/// Argomento dell'avvio automatico: parte nell'area di notifica, senza finestra.
pub const HIDDEN_ARG: &str = "--hidden";
pub const MAIN_WINDOW: &str = "main";
const TRAY: &str = "main";
/// Lascia finire l'avvio, e la connessione di rete dopo l'accensione.
const FIRST_RUN: Duration = Duration::from_secs(20);
/// Un controllo frequente dell'orologio regge sospensione e cambio dell'ora.
const INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Falso se l'icona non c'è: nascondere la finestra la renderebbe irraggiungibile.
struct TrayAvailable(AtomicBool);

pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    let tray = create_tray(app);
    if let Err(error) = &tray {
        tracing::warn!(%error, "icona nell'area di notifica non disponibile");
    }
    app.manage(TrayAvailable(AtomicBool::new(tray.is_ok())));
    let reopen = updates::take_reopen(app);
    if reopen || tray.is_err() || !std::env::args().any(|arg| arg == HIDDEN_ARG) {
        show_window(app);
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_RUN).await;
        let mut last_update_check = None;
        loop {
            if let Err(error) = background::run_due(&handle).await {
                tracing::warn!(kind = error.kind, "attività periodiche non riuscite");
            }
            updates::check_if_due(&handle, &mut last_update_check).await;
            tokio::time::sleep(INTERVAL).await;
        }
    });
}

pub fn show_window<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let shown = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(error) = shown {
        tracing::warn!(%error, "finestra non mostrata");
    }
}

/// Nascosta e non eliminata, così può tornare se l'aggiornamento non parte.
pub fn set_tray_visible<R: Runtime>(app: &AppHandle<R>, visible: bool) {
    if let Some(tray) = app.tray_by_id(TRAY)
        && let Err(error) = tray.set_visible(visible)
    {
        tracing::warn!(%error, visible, "icona nell'area di notifica non aggiornata");
    }
}

/// Chiudere la finestra la nasconde: ricevute e promemoria continuano.
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event
        && window
            .try_state::<TrayAvailable>()
            .is_some_and(|tray| tray.0.load(Ordering::Relaxed))
        && window.hide().is_ok()
    {
        api.prevent_close();
    }
}

fn create_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Apri", true, None::<&str>)?;
    let sync = MenuItem::with_id(app, "sync", "Sincronizza ora", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Esci", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &sync, &separator, &quit])?;
    let mut tray = TrayIconBuilder::with_id(TRAY)
        .tooltip("Alloggiati")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "sync" => sync_from_tray(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn sync_from_tray<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(message) = tray_sync(&handle).await {
            notifier::show(&handle, "Ricevute Alloggiati".into(), message);
        }
    });
}

/// Sincronizza e restituisce il testo da mostrare, se serve.
async fn tray_sync<R: Runtime>(handle: &AppHandle<R>) -> Option<String> {
    let backend = handle.state::<Backend>();
    let app = match backend.app() {
        Ok(app) => app,
        Err(error) => return Some(error_text(error.kind).into()),
    };
    // Altri clic durante l'attesa non devono accodare altri giri.
    let Ok(_syncing) = backend.sync.try_lock() else {
        return Some(error_text("syncInProgress").into());
    };
    let syncs = background::sync_all(app).await;
    let notify_receipts = backend
        .blocking(|app| Ok(app.store().settings()?.notify_receipts))
        .await
        .unwrap_or(false);
    let message = tray_message(&syncs, notify_receipts);
    background::announce(
        handle,
        &BackgroundReport {
            syncs,
            ..BackgroundReport::default()
        },
    );
    message
}

/// Risposta a "Sincronizza ora"; `None` se `App` ha già notificato l'esito.
fn tray_message(syncs: &[AccountSync], notify_receipts: bool) -> Option<String> {
    if syncs.is_empty() {
        return Some("Nessun account: aggiungilo nelle impostazioni.".into());
    }
    // Il rifiuto delle credenziali lo notifica `App`, nel momento in cui avviene.
    let notified = |kind| matches!(kind, "credentials" | "missingCredentials");
    let errors = || syncs.iter().filter_map(|s| s.error.as_ref());
    if let Some(error) = errors().find(|e| !notified(e.kind)) {
        return Some(error_text(error.kind).into());
    }
    let reports = || syncs.iter().filter_map(|s| s.report.as_ref());
    if reports().any(|r| r.failed > 0 || !r.complete) {
        return Some("Alcune ricevute non sono state scaricate: riprova più tardi.".into());
    }
    match reports().map(|r| r.downloaded).sum::<usize>() {
        0 if errors().next().is_some() => None,
        0 => Some("Nessuna nuova ricevuta.".into()),
        _ if notify_receipts => None,
        1 => Some("Una ricevuta scaricata.".into()),
        n => Some(format!("{n} ricevute scaricate.")),
    }
}

/// Testo fisso: il messaggio dell'errore può citare utente e cartelle, e le notifiche
/// restano visibili fuori dall'app.
fn error_text(kind: &str) -> &'static str {
    match kind {
        "syncPaused" => {
            "Scaricamento sospeso: aggiorna password e WSKEY nelle impostazioni dell'app."
        }
        "syncInProgress" => "Sincronizzazione già in corso.",
        "network" => "Servizio non raggiungibile: riprova più tardi.",
        "maintenance" => "Servizio in manutenzione: riprova più tardi.",
        _ => "Sincronizzazione non riuscita: apri l'app per i dettagli.",
    }
}

#[cfg(test)]
mod tests {
    use alloggiati_app::{AppError, SyncReport};
    use jiff::civil::date;

    use super::*;

    fn done(downloaded: usize) -> AccountSync {
        let day = date(2026, 12, 28);
        AccountSync::new(
            1,
            Ok(SyncReport {
                account_id: 1,
                from: day,
                to: day,
                days: Vec::new(),
                downloaded,
                failed: 0,
                purged: 0,
                complete: true,
            }),
        )
    }

    fn missing() -> AccountSync {
        AccountSync::new(
            2,
            Err(AppError::MissingCredentials {
                username: "BA000001".into(),
            }),
        )
    }

    #[test]
    fn tray_answers_once_and_without_account_data() {
        let paused = AccountSync::new(3, Err(AppError::SyncPaused));
        let io = AccountSync::new(
            4,
            Err(AppError::Io {
                path: "C:/Users/mario/ricevute".into(),
                source: std::io::ErrorKind::PermissionDenied.into(),
            }),
        );
        for (syncs, notify, expected) in [
            (vec![], true, Some("Nessun account")),
            (vec![done(0)], true, Some("Nessuna nuova")),
            (vec![done(2)], true, None),
            (vec![done(2), done(1)], false, Some("3 ricevute")),
            (vec![missing()], true, None),
            (vec![missing(), done(1)], false, Some("Una ricevuta")),
            (vec![missing(), paused], true, Some("Scaricamento sospeso")),
            (vec![io], true, Some("Sincronizzazione non riuscita")),
        ] {
            let message = tray_message(&syncs, notify);
            match (&message, expected) {
                (None, None) => {}
                (Some(text), Some(start)) => assert!(text.starts_with(start), "{text}"),
                _ => panic!("{message:?} invece di {expected:?}"),
            }
        }
    }
}
