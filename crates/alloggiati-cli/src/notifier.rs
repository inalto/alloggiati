//! Notifiche del sistema operativo durante `sync`.

use std::sync::Arc;

use alloggiati_app::{Notifier, NullNotifier};

use crate::cli::SyncArgs;

#[cfg(all(
    feature = "desktop-notifications",
    any(windows, target_os = "macos", target_os = "linux")
))]
mod desktop {
    use std::{
        sync::{Mutex, PoisonError},
        thread::{self, JoinHandle},
    };

    use alloggiati_app::{Notification, Notifier};

    /// Ogni notifica parte da un thread suo: su Linux passa da D-Bus con chiamate
    /// bloccanti, non ammesse dentro il runtime asincrono.
    #[derive(Default)]
    pub struct DesktopNotifier(Mutex<Vec<JoinHandle<()>>>);

    impl DesktopNotifier {
        /// Attende le notifiche in corso, altrimenti perse all'uscita del processo.
        pub fn wait(&self) {
            let pending =
                std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
            for thread in pending {
                let _ = thread.join();
            }
        }
    }

    impl Notifier for DesktopNotifier {
        fn notify(&self, n: Notification) {
            let handle = thread::spawn(move || {
                let shown = notify_rust::Notification::new()
                    .appname("Alloggiati")
                    .summary(&n.title)
                    .body(&n.body)
                    .show();
                if let Err(error) = shown {
                    crate::note(&format!("Avviso: notifica non mostrata: {error}"));
                }
            });
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(handle);
        }
    }
}

/// Notifiche da attendere prima di uscire.
#[derive(Default)]
pub struct Pending {
    #[cfg(all(
        feature = "desktop-notifications",
        any(windows, target_os = "macos", target_os = "linux")
    ))]
    desktop: Option<Arc<desktop::DesktopNotifier>>,
}

impl Pending {
    pub fn wait(&self) {
        #[cfg(all(
            feature = "desktop-notifications",
            any(windows, target_os = "macos", target_os = "linux")
        ))]
        if let Some(desktop) = &self.desktop {
            desktop.wait();
        }
    }
}

/// Canale richiesto dagli argomenti. ntfy non c'entra: lo gestisce già `App`.
pub fn from_args(args: &SyncArgs) -> (Arc<dyn Notifier>, Pending) {
    #[cfg(all(
        feature = "desktop-notifications",
        any(windows, target_os = "macos", target_os = "linux")
    ))]
    if args.notify {
        let desktop = Arc::new(desktop::DesktopNotifier::default());
        let pending = Pending {
            desktop: Some(Arc::clone(&desktop)),
        };
        return (desktop, pending);
    }
    let _ = args;
    (Arc::new(NullNotifier), Pending::default())
}
