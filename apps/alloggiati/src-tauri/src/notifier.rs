//! Notifiche locali. L'inoltro a ntfy lo fa già `App`, secondo le impostazioni.

use alloggiati_app::{Notification, Notifier};
use tauri::{AppHandle, Runtime};
use tauri_plugin_notification::{NotificationExt, PermissionState};

pub struct TauriNotifier<R: Runtime>(pub AppHandle<R>);

impl<R: Runtime> Notifier for TauriNotifier<R> {
    fn notify(&self, n: Notification) {
        show(&self.0, n.title, n.body);
    }
}

/// Mostra una notifica senza bloccare il chiamante.
pub fn show<R: Runtime>(app: &AppHandle<R>, title: String, body: String) {
    let app = app.clone();
    // Su mobile le chiamate al plugin attendono il thread principale.
    tauri::async_runtime::spawn_blocking(move || {
        let shown = request_permission(&app).and_then(|granted| {
            if granted {
                app.notification()
                    .builder()
                    .title(title)
                    .body(body)
                    .show()?;
            }
            Ok(())
        });
        if let Err(error) = shown {
            tracing::warn!(%error, "notifica non mostrata");
        }
    });
}

/// Vero se le notifiche sono già permesse. Bloccante su mobile.
pub fn is_permitted<R: Runtime>(app: &AppHandle<R>) -> tauri_plugin_notification::Result<bool> {
    Ok(app.notification().permission_state()? == PermissionState::Granted)
}

/// Chiede il permesso se l'utente non ha ancora scelto. Bloccante su mobile.
pub fn request_permission<R: Runtime>(
    app: &AppHandle<R>,
) -> tauri_plugin_notification::Result<bool> {
    let state = match app.notification().permission_state()? {
        PermissionState::Prompt | PermissionState::PromptWithRationale => {
            app.notification().request_permission()?
        }
        decided => decided,
    };
    Ok(state == PermissionState::Granted)
}
