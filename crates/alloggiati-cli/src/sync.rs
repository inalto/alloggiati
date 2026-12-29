//! `sync` e `login-check`: le operazioni che contattano il servizio.

use std::io::Write;

use alloggiati_app::{App, AppError, DayOutcome, SyncReport, TIME_ZONE};
use alloggiati_store::Store;

use crate::{
    accounts::find,
    error::{CliError, Exit, Result, app_exit},
    note,
};

/// Un'attività pianificata senza account è mal configurata: meglio dirlo che uscire con 0.
pub fn require_accounts(store: &Store) -> Result<()> {
    if store.accounts().map_err(AppError::from)?.is_empty() {
        return Err(CliError::Invalid(
            "nessun account: aggiungine uno con `alloggiati accounts add <utente>`".into(),
        ));
    }
    Ok(())
}

/// Scarica le ricevute di tutti gli account. Il codice di uscita è il più grave.
pub async fn receipts(app: &App, out: &mut dyn Write) -> Result<Exit> {
    let accounts = app.store().accounts().map_err(AppError::from)?;
    let mut exit = Exit::Ok;
    for (id, result) in app.sync_all().await {
        let name = accounts
            .iter()
            .find(|a| a.id == id)
            .map_or("Archivio", |a| a.username.as_str());
        match result {
            Ok(report) => {
                print_report(name, &report, out)?;
                if !report.complete || report.failed > 0 {
                    exit = exit.max(Exit::Failure);
                }
            }
            Err(error) => {
                note(&format!("{name}: {error}"));
                exit = exit.max(app_exit(&error));
            }
        }
    }
    writeln!(
        out,
        "Cartella delle ricevute: {}",
        app.receipts_dir()?.display()
    )?;
    Ok(exit)
}

fn print_report(name: &str, report: &SyncReport, out: &mut dyn Write) -> Result<()> {
    write!(out, "{name}: ricevute scaricate {}", report.downloaded)?;
    if report.failed > 0 {
        write!(out, ", giorni non riusciti {}", report.failed)?;
    }
    if report.purged > 0 {
        write!(
            out,
            ", arrivi con dati personali cancellati {}",
            report.purged
        )?;
    }
    writeln!(out)?;
    for day in &report.days {
        let outcome = match day.outcome {
            DayOutcome::Downloaded => "scaricata",
            DayOutcome::NotReady => "non ancora disponibile",
            DayOutcome::Failed => "non riuscita",
            DayOutcome::NoSubmissions => continue,
        };
        write!(out, "  {}  {outcome}", day.date.strftime("%d/%m/%Y"))?;
        if let Some(message) = &day.message {
            write!(out, ": {message}")?;
        }
        writeln!(out)?;
    }
    if !report.complete {
        note(&format!(
            "{name}: il servizio non ha risposto a tutte le richieste, riprova più tardi"
        ));
    }
    Ok(())
}

/// Verifica le credenziali di un account o di tutti.
pub async fn login_check(app: &App, wanted: Option<&str>, out: &mut dyn Write) -> Result<Exit> {
    let accounts = match wanted {
        Some(wanted) => vec![find(app.store(), wanted)?],
        None => app.store().accounts().map_err(AppError::from)?,
    };
    let mut exit = Exit::Ok;
    for account in accounts {
        match app.login_check(account.id).await {
            Ok(info) => {
                let expires = info.expires.in_tz(TIME_ZONE).map_err(AppError::from)?;
                writeln!(
                    out,
                    "{}: accesso riuscito (sessione valida fino alle {})",
                    info.username,
                    expires.strftime("%H:%M")
                )?;
            }
            Err(error) => {
                note(&format!("{}: {error}", account.username));
                exit = exit.max(app_exit(&error));
            }
        }
    }
    Ok(exit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Bench, Service};

    async fn run(bench: &Bench) -> (Exit, String) {
        let mut out = Vec::new();
        let exit = receipts(&bench.app, &mut out).await.unwrap();
        (exit, String::from_utf8(out).unwrap())
    }

    #[tokio::test]
    async fn successful_sync() {
        let bench = Bench::new().await;
        assert!(require_accounts(bench.app.store()).is_err());
        bench.account("BA000001").await;
        assert!(require_accounts(bench.app.store()).is_ok());
        let (exit, out) = run(&bench).await;
        assert_eq!(exit, Exit::Ok);
        assert!(out.contains("BA000001: ricevute scaricate 30\n"), "{out}");
        assert_eq!(out.matches("  scaricata\n").count(), 30);
    }

    #[tokio::test]
    async fn unreachable_service_exits_with_1() {
        let bench = Bench::new().await;
        bench.account("BA000001").await;
        bench.set(Service::ReceiptsDown);
        let (exit, out) = run(&bench).await;
        assert_eq!(exit, Exit::Failure);
        assert!(out.contains("giorni non riusciti 2"), "{out}");
    }

    #[tokio::test]
    async fn refused_days_exit_with_1_even_if_complete() {
        let bench = Bench::new().await;
        bench.account("BA000001").await;
        bench.set(Service::ReceiptsRefused);
        let (exit, out) = run(&bench).await;
        assert_eq!(exit, Exit::Failure);
        assert!(out.contains("giorni non riusciti 30"), "{out}");
    }

    #[tokio::test]
    async fn wrong_credentials_exit_with_2_until_fixed() {
        let bench = Bench::new().await;
        bench.account("BA000001").await;
        bench.set(Service::WrongCredentials);
        let out = &mut Vec::new();
        assert_eq!(
            login_check(&bench.app, None, out).await.unwrap(),
            Exit::Credentials
        );
        // Sospesa: nessuna nuova richiesta al servizio.
        let before = bench.calls("GenerateToken").await.len();
        assert_eq!(run(&bench).await.0, Exit::Credentials);
        assert_eq!(bench.calls("GenerateToken").await.len(), before);

        bench.set(Service::Working);
        let checked = login_check(&bench.app, Some("ba000001"), out).await;
        assert_eq!(checked.unwrap(), Exit::Ok);
        assert!(String::from_utf8_lossy(out).contains("accesso riuscito"));
        assert_eq!(run(&bench).await.0, Exit::Ok);
        assert!(login_check(&bench.app, Some("ALTRO"), out).await.is_err());
    }

    #[tokio::test]
    async fn the_worst_account_decides_the_exit_code() {
        let bench = Bench::new().await;
        bench.account("BA000001").await;
        bench.account("SBAGLIATO").await;
        let (exit, out) = run(&bench).await;
        assert_eq!(exit, Exit::Credentials);
        assert!(out.contains("BA000001: ricevute scaricate 30"));
    }
}
