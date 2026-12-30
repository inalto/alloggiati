//! App Alloggiati: comandi per l'interfaccia sopra i casi d'uso di `alloggiati-app`.

mod backend;
mod background;
mod captures;
mod commands;
#[cfg(desktop)]
mod desktop;
mod error;
mod notifier;
#[cfg(desktop)]
mod updates;

use tauri::Manager;

/// Punto di ingresso su mobile.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    start();
}

/// Avvia l'app e attende l'uscita. Falso se non è riuscita a partire.
pub fn start() -> bool {
    // Livello fisso: più in basso le librerie HTTP potrebbero scrivere le richieste.
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing_subscriber::filter::LevelFilter::WARN)
        .with_writer(std::io::stderr)
        .try_init();

    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder
        // Per primo: la seconda istanza deve fermarsi prima di aprire l'archivio.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|arg| arg == desktop::HIDDEN_ARG) {
                desktop::show_window(app);
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![desktop::HIDDEN_ARG]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(desktop::on_window_event);

    let built = builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            app.manage(backend::Backend::open(app.handle()));
            // Le tabelle si leggono al primo uso: meglio prima che l'utente cerchi un comune.
            tauri::async_runtime::spawn_blocking(alloggiati_domain::Tables::embedded);
            // Bloccante su Android, dove risponde il thread principale.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                if captures::discard(&handle).is_err() {
                    tracing::warn!("foto temporanee non eliminate");
                }
            });
            #[cfg(desktop)]
            desktop::setup(app.handle());
            Ok(())
        })
        .invoke_handler(commands::handler())
        .build(tauri::generate_context!());
    match built {
        Ok(app) => {
            app.run(|_app, _event| {
                #[cfg(target_os = "macos")]
                if let tauri::RunEvent::Reopen { .. } = _event {
                    desktop::show_window(_app);
                }
            });
            true
        }
        Err(error) => {
            tracing::error!(%error, "avvio non riuscito");
            false
        }
    }
}
