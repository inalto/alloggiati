//! Solo computer: ricerca e installazione delle versioni nuove.
//!
//! Le versioni arrivano dalle release GitHub indicate in `tauri.conf.json`, e il plugin
//! rifiuta i pacchetti non firmati con la nostra chiave. L'interfaccia non ha accesso al
//! plugin: usa solo i comandi di `commands/updates.rs`.

use std::time::{Duration, Instant};

use alloggiati_store::Store;
use jiff::{SignedDuration, Timestamp};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_updater::{Error, Update, Updater, UpdaterExt};

use crate::{
    backend::{Backend, blocking},
    desktop::{self, MAIN_WINDOW},
    error::{UiError, UiResult},
    notifier,
};

/// Il controllo automatico ha trovato una versione nuova.
pub const AVAILABLE_EVENT: &str = "update-available";
pub const PROGRESS_EVENT: &str = "update-progress";
const PROGRESS_INTERVAL: Duration = Duration::from_millis(150);

const CHECK_EVERY: SignedDuration = SignedDuration::from_hours(24);
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Senza dati per questo tempo lo scaricamento è fermo.
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Ultima versione segnalata con una notifica di sistema.
const NOTIFIED_KEY: &str = "update_notified";
/// Dopo l'aggiornamento la finestra va mostrata anche se l'app era partita nascosta.
const REOPEN_KEY: &str = "update_reopen";

/// Versione nuova disponibile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    current_version: String,
    /// Testo semplice, scritto da chi pubblica la release.
    notes: Option<String>,
    /// Istante di pubblicazione, UTC ISO 8601.
    date: Option<String>,
    /// Falso se va scaricata a mano dalla pagina dei download.
    can_install: bool,
}

/// `total` manca se il server non dichiara la dimensione.
#[derive(Debug, Clone, Serialize)]
struct UpdateProgress {
    downloaded: u64,
    total: Option<u64>,
}

pub async fn check<R: Runtime>(handle: &AppHandle<R>) -> UiResult<Option<UpdateInfo>> {
    let update = find(handle).await?;
    Ok(update.map(|update| info(&update, can_install(handle))))
}

async fn find<R: Runtime>(handle: &AppHandle<R>) -> UiResult<Option<Update>> {
    updater(handle)
        .map_err(ui_error)?
        .check()
        .await
        .map_err(ui_error)
}

fn updater<R: Runtime>(handle: &AppHandle<R>) -> tauri_plugin_updater::Result<Updater> {
    let exiting = handle.clone();
    handle
        .updater_builder()
        // Solo Windows, prima di avviare l'installatore. Il gancio predefinito elimina l'icona e
        // nasconde la finestra: se l'installatore non parte, l'app resterebbe aperta ma invisibile.
        // L'icona va comunque tolta, perché alla chiusura il sistema la lascerebbe lì.
        .on_before_exit(move || desktop::set_tray_visible(&exiting, false))
        // Vale solo per il controllo: lo scaricamento può durare di più.
        .timeout(CHECK_TIMEOUT)
        .configure_client(|client| {
            client
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(READ_TIMEOUT)
        })
        .build()
}

fn info(update: &Update, can_install: bool) -> UpdateInfo {
    UpdateInfo {
        version: update.version.clone(),
        current_version: update.current_version.clone(),
        notes: update
            .body
            .as_deref()
            .map(str::trim)
            .filter(|notes| !notes.is_empty())
            .map(str::to_owned),
        date: update
            .date
            .and_then(|date| Timestamp::from_second(date.unix_timestamp()).ok())
            .map(|date| date.to_string()),
        can_install,
    }
}

/// Su Linux si sostituisce da sola solo l'AppImage: gli altri pacchetti li gestisce il
/// sistema, con i permessi di amministratore.
#[cfg(target_os = "linux")]
fn can_install<R: Runtime>(handle: &AppHandle<R>) -> bool {
    let env = handle.env();
    let mounted = env.appdir.and_then(|dir| std::fs::canonicalize(dir).ok());
    std::env::current_exe()
        .is_ok_and(|exe| is_appimage(env.appimage.as_deref(), mounted.as_deref(), &exe))
}

/// `APPIMAGE` da sola non basta: la eredita anche chi viene avviato da un'altra AppImage.
#[cfg(any(target_os = "linux", test))]
fn is_appimage(
    appimage: Option<&std::ffi::OsStr>,
    mounted: Option<&std::path::Path>,
    exe: &std::path::Path,
) -> bool {
    appimage.is_some() && mounted.is_some_and(|dir| exe.starts_with(dir))
}

#[cfg(not(target_os = "linux"))]
fn can_install<R: Runtime>(_handle: &AppHandle<R>) -> bool {
    true
}

/// Scarica, verifica la firma, installa e riavvia. Se riesce non ritorna.
pub async fn install<R: Runtime>(handle: &AppHandle<R>) -> UiResult<()> {
    if !can_install(handle) {
        return Err(UiError::new(
            "unsupported",
            "Questa installazione non si aggiorna da sola: scarica la nuova versione dalla pagina dei download",
        ));
    }
    download_and_restart(handle).await
}

async fn download_and_restart<R: Runtime>(handle: &AppHandle<R>) -> UiResult<()> {
    let backend = handle.state::<Backend>();
    let Ok(_installing) = backend.update.try_lock() else {
        return Err(UiError::new("busy", "Aggiornamento già in corso"));
    };
    ensure_idle(&backend)?;
    let update = find(handle)
        .await?
        .ok_or_else(|| UiError::new("update", "L'app è già aggiornata"))?;
    let package = download(handle, &update).await?;

    // L'installazione chiude l'app: ciò che è partito durante lo scaricamento deve finire, e
    // da qui non deve partire altro. Stesso ordine di `background::run_due`.
    let _due_tasks = backend.due_tasks.lock().await;
    let _syncing = backend.sync.lock().await;
    let _submitting = backend.submissions.write().await;

    // Prima: su Windows l'app si chiude durante `install`.
    set_reopen(&backend, true).await;
    if let Err(error) = blocking(move || update.install(package).map_err(ui_error)).await {
        desktop::set_tray_visible(handle, true);
        set_reopen(&backend, false).await;
        return Err(error);
    }
    handle.restart()
}

/// Meglio dirlo subito che dopo aver scaricato tutto.
fn ensure_idle(backend: &Backend) -> UiResult<()> {
    if backend.submissions.try_write().is_err() {
        return Err(UiError::new(
            "busy",
            "È in corso un invio di schedine: aggiorna quando è finito",
        ));
    }
    if backend.sync.try_lock().is_err() {
        return Err(UiError::new(
            "busy",
            "È in corso la sincronizzazione delle ricevute: aggiorna quando è finita",
        ));
    }
    Ok(())
}

async fn download<R: Runtime>(handle: &AppHandle<R>, update: &Update) -> UiResult<Vec<u8>> {
    let emit = |downloaded, total| {
        // Un avanzamento perso non deve fermare lo scaricamento.
        let _ = handle.emit(PROGRESS_EVENT, UpdateProgress { downloaded, total });
    };
    let mut downloaded = 0;
    let mut last: Option<Instant> = None;
    let package = update
        .download(
            |chunk, total| {
                downloaded += chunk as u64;
                if last.is_none_or(|t| t.elapsed() >= PROGRESS_INTERVAL) {
                    last = Some(Instant::now());
                    emit(downloaded, total);
                }
            },
            || (),
        )
        .await
        .map_err(download_error)?;
    let size = package.len() as u64;
    emit(size, Some(size));
    Ok(package)
}

async fn set_reopen(backend: &Backend, reopen: bool) {
    let saved = backend
        .blocking(move |app| Ok(app.store().set_value(REOPEN_KEY, &reopen)?))
        .await;
    if let Err(error) = saved {
        tracing::warn!(
            kind = error.kind,
            "riapertura dopo l'aggiornamento non salvata"
        );
    }
}

/// Vero una volta sola, al primo avvio dopo un aggiornamento chiesto dall'utente.
pub fn take_reopen<R: Runtime>(handle: &AppHandle<R>) -> bool {
    let backend = handle.state::<Backend>();
    let Ok(app) = backend.app() else { return false };
    let reopen = matches!(app.store().value(REOPEN_KEY), Ok(Some(true)));
    if reopen && app.store().set_value(REOPEN_KEY, &false).is_err() {
        tracing::warn!("riapertura dopo l'aggiornamento non azzerata");
    }
    reopen
}

/// Controllo automatico, al massimo uno al giorno. Avvisa e basta: non installa mai.
pub async fn check_if_due<R: Runtime>(handle: &AppHandle<R>, last: &mut Option<Timestamp>) {
    let now = Timestamp::now();
    // Un'app in sviluppo non va sostituita con quella pubblicata.
    if tauri::is_dev() || !is_due(*last, now) {
        return;
    }
    let enabled = handle
        .state::<Backend>()
        .blocking(|app| Ok(app.store().settings()?.check_updates))
        .await;
    if !enabled.unwrap_or(false) {
        return;
    }
    let found = check(handle).await;
    // Senza rete non è un controllo: si riprova al prossimo giro.
    if !matches!(&found, Err(error) if error.kind == "network") {
        *last = Some(now);
    }
    match found {
        Ok(Some(info)) => announce(handle, info).await,
        Ok(None) => {}
        Err(error) => tracing::warn!(kind = error.kind, "ricerca aggiornamenti non riuscita"),
    }
}

/// Anche se l'orologio è stato spostato indietro di molto.
fn is_due(last: Option<Timestamp>, now: Timestamp) -> bool {
    last.is_none_or(|last| now.duration_since(last).abs() >= CHECK_EVERY)
}

async fn announce<R: Runtime>(handle: &AppHandle<R>, info: UpdateInfo) {
    if let Err(error) = handle.emit(AVAILABLE_EVENT, &info) {
        tracing::warn!(%error, "interfaccia non avvisata");
    }
    let hidden = handle
        .get_webview_window(MAIN_WINDOW)
        .is_some_and(|window| !window.is_visible().unwrap_or(true));
    if !hidden {
        return;
    }
    let fresh = handle
        .state::<Backend>()
        .blocking(move |app| take_unnotified(app.store(), &info.version))
        .await;
    if fresh.unwrap_or(false) {
        notifier::show(
            handle,
            "Aggiornamento disponibile".into(),
            "C'è una nuova versione di Alloggiati: apri l'app per installarla.".into(),
        );
    }
}

/// Vero solo la prima volta per ogni versione, anche dopo un riavvio.
fn take_unnotified(store: &Store, version: &str) -> UiResult<bool> {
    if store.value::<String>(NOTIFIED_KEY)?.as_deref() == Some(version) {
        return Ok(false);
    }
    store.set_value(NOTIFIED_KEY, version)?;
    Ok(true)
}

/// Per reqwest una connessione caduta a metà è un errore di decodifica, che durante il
/// controllo significa invece `latest.json` illeggibile.
fn download_error(error: Error) -> UiError {
    ui_error(match error {
        Error::Reqwest(e) => Error::Network(e.to_string()),
        other => other,
    })
}

/// I testi del plugin sono in inglese e tecnici: restano solo nel registro di sistema.
fn ui_error(error: Error) -> UiError {
    tracing::warn!(%error, "aggiornamento non riuscito");
    match error {
        Error::Reqwest(e) if e.is_decode() => unreadable_release(),
        Error::Reqwest(_) => UiError::new(
            "network",
            "Impossibile raggiungere la pagina delle versioni: controlla la connessione e riprova",
        ),
        Error::Network(_) => UiError::new(
            "network",
            "Scaricamento della nuova versione non riuscito: riprova più tardi",
        ),
        Error::ReleaseNotFound | Error::Serialization(_) | Error::Semver(_) => unreadable_release(),
        Error::TargetNotFound(_)
        | Error::TargetsNotFound(_)
        | Error::UnsupportedArch
        | Error::UnsupportedOs => UiError::new(
            "unsupported",
            "La nuova versione non ha un pacchetto adatto a questo computer",
        ),
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => UiError::new(
            "update",
            "La firma dell'aggiornamento non è valida: non è stato installato nulla",
        ),
        Error::PreviousAppNotRestored(path) => UiError::new(
            "io",
            format!(
                "Installazione non riuscita. La versione precedente è in {}",
                path.display()
            ),
        ),
        Error::Io(_) | Error::TempDirNotOnSameMountPoint | Error::TempDirNotFound => UiError::new(
            "io",
            "Installazione non riuscita: controlla lo spazio libero e i permessi, poi riprova",
        ),
        _ => UiError::new(
            "update",
            "Aggiornamento non riuscito: riprova o scarica la nuova versione dalla pagina dei download",
        ),
    }
}

fn unreadable_release() -> UiError {
    UiError::new(
        "update",
        "Le informazioni sull'ultima versione non sono disponibili: riprova più tardi",
    )
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsStr,
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        path::Path,
        sync::{Arc, Mutex},
        thread,
    };

    use serde_json::{Value, json};
    use tauri::{
        Listener,
        test::{MockRuntime, mock_builder, mock_context, noop_assets},
    };

    use super::*;

    const CONFIG: &str = include_str!("../tauri.conf.json");
    const PACKAGE: &str = "pacchetto di prova";
    /// Firma di [`PACKAGE`] fatta con una chiave qualsiasi, che non è la nostra.
    const FOREIGN_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUeUhVZUlHS3FJYlVuM1VsVzFIeVVRRkFKanhFZlg0SUx2OUhtSW5IUEhaNGhzOENqNWdZY0xMdSswT3JGV2tLZUFLbW5SenhGTi90dlM2bEd4ZjQ3a0UzN3ozdVBFWlFnPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTg3NTMyCWZpbGU6cGFjY2hldHRvCk1xYkNPY3pMZXBYYkNIaU5RUXluNWMwNm53ZnVBb1F4c2NkenZLdTZZU25KYjRwdlNqSy9jRWQyWUZnREF2T2xkM3g5TEZ2bzhHVXBadDZVbWFzQUNRPT0K";

    fn updater_config() -> Value {
        let config: Value = serde_json::from_str(CONFIG).unwrap();
        config["plugins"]["updater"].clone()
    }

    /// App con la configurazione vera, tranne l'indirizzo.
    fn app(endpoint: &str) -> tauri::App<MockRuntime> {
        let mut config = updater_config();
        config["endpoints"] = json!([endpoint]);
        config["dangerousInsecureTransportProtocol"] = json!(true);
        let mut context = mock_context(noop_assets());
        context
            .config_mut()
            .plugins
            .0
            .insert("updater".into(), config);
        let unavailable = Err(UiError::new("store", "Nessun archivio"));
        mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .manage(Backend::new(unavailable))
            .build(context)
            .unwrap()
    }

    /// Server locale: `/latest.json` con la versione indicata e, altrove, il pacchetto.
    fn serve(version: Option<&'static str>) -> String {
        serve_cut(version, 0)
    }

    /// Come [`serve`], ma al pacchetto mancano gli ultimi `missing` byte dichiarati.
    fn serve_cut(version: Option<&'static str>, missing: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let endpoint = format!("{base}/latest.json");
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let request = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let (status, body, missing) = match version {
                    None => ("404 Not Found", String::new(), 0),
                    Some(version) if request.contains("latest.json") => {
                        ("200 OK", manifest(&base, version), 0)
                    }
                    Some(_) => ("200 OK", PACKAGE.to_owned(), missing),
                };
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len() + missing
                )
                .unwrap();
            }
        });
        endpoint
    }

    fn manifest(base: &str, version: &str) -> String {
        let package = json!({"url": format!("{base}/pacchetto"), "signature": FOREIGN_SIGNATURE});
        let platforms: serde_json::Map<_, _> = ["windows", "darwin", "linux"]
            .iter()
            .flat_map(|os| ["x86_64", "aarch64"].map(|arch| format!("{os}-{arch}")))
            .map(|target| (target, package.clone()))
            .collect();
        json!({"version": version, "notes": " Novità \n", "pub_date": "2027-01-02T10:00:00+01:00", "platforms": platforms})
            .to_string()
    }

    #[test]
    fn configuration_points_to_our_signed_releases() {
        let config = updater_config();
        assert_eq!(
            config["endpoints"],
            json!(["https://github.com/inalto/alloggiati/releases/latest/download/latest.json"])
        );
        // Senza, un `latest.json` alterato potrebbe far installare una vecchia versione autentica.
        assert_eq!(config["requireSignedVersion"], json!(true));
        assert!(config["pubkey"].as_str().is_some_and(|key| !key.is_empty()));
        for flag in config.as_object().unwrap().keys() {
            assert!(!flag.starts_with("dangerous"), "{flag}");
        }
    }

    #[test]
    fn check_tells_new_same_missing_and_unreachable_apart() {
        let result = |endpoint: &str| {
            let app = app(endpoint);
            tauri::async_runtime::block_on(check(app.handle()))
        };
        let info = result(&serve(Some("99.0.0"))).unwrap().unwrap();
        assert_eq!(
            (
                info.version.as_str(),
                info.notes.as_deref(),
                info.date.as_deref()
            ),
            ("99.0.0", Some("Novità"), Some("2027-01-02T09:00:00Z"))
        );
        assert_eq!(info.can_install, !cfg!(target_os = "linux"));
        assert_eq!(result(&serve(Some("0.0.0"))), Ok(None));
        assert_eq!(result(&serve(None)).unwrap_err().kind, "update");
        let closed = "http://127.0.0.1:1/latest.json";
        assert_eq!(result(closed).unwrap_err().kind, "network");
    }

    #[test]
    fn package_signed_by_others_is_refused() {
        let app = app(&serve(Some("99.0.0")));
        let progress = Arc::new(Mutex::new(Vec::<Value>::new()));
        let seen = Arc::clone(&progress);
        app.listen_any(PROGRESS_EVENT, move |event| {
            let payload = serde_json::from_str(event.payload()).unwrap();
            seen.lock().unwrap().push(payload);
        });
        let error = tauri::async_runtime::block_on(download_and_restart(app.handle())).unwrap_err();
        assert!(error.message.starts_with("La firma"), "{}", error.message);
        let size = PACKAGE.len();
        assert_eq!(
            progress.lock().unwrap().first(),
            Some(&json!({"downloaded": size, "total": size}))
        );
    }

    #[test]
    fn interrupted_download_is_a_network_error() {
        let app = app(&serve_cut(Some("99.0.0"), 10));
        let error = tauri::async_runtime::block_on(download_and_restart(app.handle())).unwrap_err();
        assert_eq!(error.kind, "network");
        assert!(
            error.message.starts_with("Scaricamento"),
            "{}",
            error.message
        );
    }

    #[test]
    fn only_our_own_appimage_updates_itself() {
        let ours = Path::new("/tmp/.mount_Allogg/usr/bin/alloggiati-gui");
        let mounted = Some(Path::new("/tmp/.mount_Allogg"));
        let file = Some(OsStr::new("/home/anna/Alloggiati.AppImage"));
        assert!(is_appimage(file, mounted, ours));
        assert!(!is_appimage(None, None, ours));
        assert!(!is_appimage(None, mounted, ours));
        assert!(!is_appimage(file, None, ours));
        // Installata da .deb e avviata da un'altra AppImage.
        let installed = Path::new("/usr/bin/alloggiati-gui");
        assert!(!is_appimage(file, mounted, installed));
    }

    #[test]
    fn nothing_is_installed_during_other_work() {
        let app = app("http://127.0.0.1:1/latest.json");
        let handle = app.handle();
        let backend = handle.state::<Backend>();
        tauri::async_runtime::block_on(async {
            let kind = async || download_and_restart(handle).await.unwrap_err().kind;
            {
                let _submitting = backend.submissions.read().await;
                assert_eq!(kind().await, "busy");
            }
            {
                let _syncing = backend.sync.lock().await;
                assert_eq!(kind().await, "busy");
            }
            {
                let _installing = backend.update.lock().await;
                assert_eq!(kind().await, "busy");
            }
            assert_eq!(kind().await, "network");
        });
    }

    #[test]
    fn one_automatic_check_a_day() {
        let now: Timestamp = "2027-01-02T10:00:00Z".parse().unwrap();
        let ago = |hours| Some(now - SignedDuration::from_hours(hours));
        assert!(is_due(None, now));
        assert!(!is_due(ago(0), now));
        assert!(!is_due(ago(23), now));
        assert!(is_due(ago(24), now));
        // Orologio corretto all'indietro.
        assert!(is_due(ago(-48), now));
    }

    #[test]
    fn one_notification_per_version() {
        let store = Store::open_in_memory().unwrap();
        for (version, expected) in [
            ("1.0.0", true),
            ("1.0.0", false),
            ("1.1.0", true),
            ("1.1.0", false),
        ] {
            assert_eq!(take_unnotified(&store, version), Ok(expected), "{version}");
        }
    }

    #[test]
    fn plugin_errors_become_italian() {
        for (error, kind, start) in [
            (Error::ReleaseNotFound, "update", "Le informazioni"),
            (Error::Network("404".into()), "network", "Scaricamento"),
            (Error::SignatureUtf8("x".into()), "update", "La firma"),
            (
                Error::TargetsNotFound(vec!["linux-riscv64".into()]),
                "unsupported",
                "La nuova versione",
            ),
            (
                Error::Io(std::io::ErrorKind::PermissionDenied.into()),
                "io",
                "Installazione non riuscita",
            ),
            (Error::InvalidUpdaterFormat, "update", "Aggiornamento non"),
        ] {
            let error = ui_error(error);
            assert_eq!(error.kind, kind);
            assert!(error.message.starts_with(start), "{}", error.message);
        }
    }
}
