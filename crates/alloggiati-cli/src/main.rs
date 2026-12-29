//! `alloggiati`: ricevute, account, tabelle e controlli senza interfaccia grafica.
//!
//! Codici di uscita: 0 riuscito, 1 non riuscito o incompleto, 2 credenziali da
//! correggere, 64 argomenti non validi.

#![forbid(unsafe_code)]

mod accounts;
mod cli;
mod error;
mod notifier;
mod records;
mod scan;
mod sync;
mod tables;
#[cfg(test)]
mod test_support;

use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
};

use alloggiati_api::Client;
use alloggiati_app::{App, AppError, Notifier, NullNotifier};
use alloggiati_store::{Store, secrets};
use clap::FromArgMatches;

use crate::{
    cli::{AccountsAction, Action, Cli, RecordAction, TablesAction},
    error::{CliError, Exit, Result},
};

fn main() -> ExitCode {
    // Livello fisso: a livelli più bassi le librerie HTTP potrebbero scrivere le richieste.
    tracing_subscriber::fmt()
        .with_max_level(tracing_subscriber::filter::LevelFilter::WARN)
        .with_writer(io::stderr)
        .with_target(false)
        .without_time()
        .init();
    let parsed = cli::command()
        .try_get_matches()
        .and_then(|matches| Cli::from_arg_matches(&matches));
    let cli = match parsed {
        Ok(cli) => cli,
        Err(error) => {
            let _ = error.print();
            // Anche --help e --version arrivano qui, ma non sono errori.
            let exit = if error.use_stderr() {
                Exit::Usage
            } else {
                Exit::Ok
            };
            return exit.into();
        }
    };
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(CliError::from)
        .and_then(|runtime| runtime.block_on(run(cli, &mut io::stdout().lock())));
    let exit = result.unwrap_or_else(|error| {
        let exit = error.exit();
        if exit != Exit::Ok {
            note(&format!("Errore: {error}"));
        }
        exit
    });
    if exit == Exit::Credentials {
        note("Per correggere le credenziali: `alloggiati accounts add <utente>`.");
    }
    exit.into()
}

async fn run(cli: Cli, out: &mut dyn Write) -> Result<Exit> {
    let dir = cli.data_dir;
    match cli.command {
        Action::Sync(args) => {
            let store = open_store(&data_dir(dir.clone())?)?;
            sync::require_accounts(&store)?;
            let (notifier, desktop) = notifier::from_args(&args);
            let app = open_app(store, notifier, dir)?;
            let exit = sync::receipts(&app, out).await;
            desktop.wait();
            exit
        }
        Action::LoginCheck { account } => {
            let store = open_store(&data_dir(dir.clone())?)?;
            sync::require_accounts(&store)?;
            let app = open_app(store, Arc::new(NullNotifier), dir)?;
            sync::login_check(&app, account.as_deref(), out).await
        }
        Action::Accounts(AccountsAction::List) => {
            accounts::list(&open_store(&data_dir(dir)?)?, out)
        }
        Action::Accounts(AccountsAction::Add(args)) => {
            let store = open_store(&data_dir(dir.clone())?)?;
            let app = open_app(store, Arc::new(NullNotifier), dir)?;
            accounts::add(&app, args, &mut accounts::ask_secret, out).await
        }
        Action::Accounts(AccountsAction::Remove { account, yes }) => {
            let store = open_store(&data_dir(dir.clone())?)?;
            let app = open_app(store, Arc::new(NullNotifier), dir)?;
            accounts::remove(&app, &account, yes, &mut accounts::confirm, out).await
        }
        Action::Tables(TablesAction::Search(args)) => tables::search(&args, out),
        Action::Record(RecordAction::Check { file, today }) => records::check(&file, today, out),
        Action::Scan(args) => scan::run(&data_dir(dir)?, args, out).await,
    }
}

/// Cartella dei dati indicata o predefinita.
///
/// Quella predefinita deve coincidere con `app_data_dir()` di Tauri, cioè la
/// cartella dati dell'utente seguita dall'identificatore dell'app, così CLI e
/// app desktop condividono archivio e ricevute:
/// - Windows: `%APPDATA%\it.inalto.alloggiati`
/// - macOS: `~/Library/Application Support/it.inalto.alloggiati`
/// - Linux: `$XDG_DATA_HOME/it.inalto.alloggiati` (`~/.local/share/...`)
///
/// Per questo si usa `BaseDirs` e non `ProjectDirs`, che comporrebbe un percorso diverso.
fn data_dir(chosen: Option<PathBuf>) -> Result<PathBuf> {
    chosen
        .or_else(|| directories::BaseDirs::new().map(|b| b.data_dir().join(secrets::SERVICE)))
        .ok_or_else(|| {
            CliError::Invalid("cartella dell'utente non trovata: indica --data-dir".into())
        })
}

fn open_store(dir: &Path) -> Result<Store> {
    Ok(Store::open(dir).map_err(AppError::from)?)
}

/// App completa, con il portachiavi di sistema.
fn open_app(store: Store, notifier: Arc<dyn Notifier>, dir: Option<PathBuf>) -> Result<App> {
    let secrets = secrets::platform_store().map_err(AppError::from)?;
    let client = Client::new().map_err(AppError::from)?;
    Ok(App::new(store, secrets, client, notifier, data_dir(dir)?))
}

/// Messaggio per l'utente su stderr, che lascia stdout ai soli risultati.
fn note(message: &str) {
    let _ = writeln!(io::stderr(), "{message}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_data_dir_matches_tauri() {
        let dir = data_dir(None).unwrap();
        assert!(dir.is_absolute());
        assert!(dir.ends_with("it.inalto.alloggiati"));
        #[cfg(windows)]
        assert_eq!(
            dir.parent().unwrap(),
            Path::new(&std::env::var_os("APPDATA").unwrap())
        );
        assert_eq!(data_dir(Some("x".into())).unwrap(), Path::new("x"));
    }
}
