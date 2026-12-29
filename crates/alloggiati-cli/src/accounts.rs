//! `accounts list|add|remove`.

use std::{
    env,
    io::{self, IsTerminal, Write},
};

use alloggiati_app::{App, AppError};
use alloggiati_store::{Account, AccountKind, ArrivalFilter, Store, secrets::Credentials};

use crate::{
    cli::AddArgs,
    error::{CliError, Exit, Result},
    note,
};

/// Segreto da chiedere all'utente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    Password,
    Wskey,
}

impl Secret {
    const fn label(self) -> &'static str {
        match self {
            Self::Password => "la password",
            Self::Wskey => "la WSKEY",
        }
    }

    const fn variable(self) -> &'static str {
        match self {
            Self::Password => "ALLOGGIATI_PASSWORD",
            Self::Wskey => "ALLOGGIATI_WSKEY",
        }
    }
}

/// Legge il segreto dalla variabile d'ambiente o dal terminale, senza eco.
pub fn ask_secret(secret: Secret) -> Result<String> {
    let (what, variable) = (secret.label(), secret.variable());
    if let Some(value) = env::var_os(variable).filter(|v| !v.is_empty()) {
        return value
            .into_string()
            .map_err(|_| CliError::Invalid(format!("la variabile {variable} non è testo valido")));
    }
    rpassword::prompt_password(format!("Inserisci {what} (non appare): ")).map_err(|source| {
        CliError::Prompt {
            what,
            variable,
            source,
        }
    })
}

/// Chiede conferma sul terminale; senza terminale serve `--yes`.
pub fn confirm(question: &str) -> Result<bool> {
    if !io::stdin().is_terminal() {
        return Err(CliError::Invalid(
            "conferma non possibile senza terminale: usa --yes".into(),
        ));
    }
    let _ = write!(io::stderr(), "{question} [s/N] ");
    let mut answer = String::new();
    io::stdin()
        .read_line(&mut answer)
        .map_err(|e| CliError::Invalid(format!("risposta non leggibile: {e}")))?;
    Ok(matches!(
        answer.trim().to_lowercase().as_str(),
        "s" | "si" | "sì"
    ))
}

/// Account con quel nome utente (maiuscole indifferenti) o, in mancanza, quell'id.
pub fn find(store: &Store, wanted: &str) -> Result<Account> {
    let wanted = wanted.trim();
    let accounts = store.accounts().map_err(AppError::from)?;
    let position = accounts
        .iter()
        .position(|a| a.username.eq_ignore_ascii_case(wanted))
        .or_else(|| {
            let id: i64 = wanted.parse().ok()?;
            accounts.iter().position(|a| a.id == id)
        });
    position
        .and_then(|i| accounts.into_iter().nth(i))
        .ok_or_else(|| {
            CliError::Invalid(format!(
                "account \"{wanted}\" non trovato: vedi `alloggiati accounts list`"
            ))
        })
}

pub fn list(store: &Store, out: &mut dyn Write) -> Result<Exit> {
    let accounts = store.accounts().map_err(AppError::from)?;
    if accounts.is_empty() {
        note("Nessun account: aggiungine uno con `alloggiati accounts add <utente>`.");
    }
    for account in accounts {
        let kind = match account.kind {
            AccountKind::Single => "singola",
            AccountKind::Apartments => "appartamenti",
        };
        write!(
            out,
            "{:>3}  {}  {kind}  {}",
            account.id, account.username, account.label
        )?;
        if let Some(apartment) = account.default_apartment {
            write!(out, "  [appartamento {apartment}]")?;
        }
        writeln!(out)?;
    }
    Ok(Exit::Ok)
}

/// Crea l'account o aggiorna quello con lo stesso nome utente.
pub async fn add(
    app: &App,
    args: AddArgs,
    ask: &mut dyn FnMut(Secret) -> Result<String>,
    out: &mut dyn Write,
) -> Result<Exit> {
    let username = args.username.trim();
    if username.is_empty() {
        return Err(CliError::Invalid("il nome utente è vuoto".into()));
    }
    let existing = app
        .store()
        .accounts()
        .map_err(AppError::from)?
        .into_iter()
        .find(|a| a.username.eq_ignore_ascii_case(username));
    let updating = existing.is_some();
    let mut account = existing.unwrap_or_else(|| Account {
        id: 0,
        label: username.to_owned(),
        username: username.to_owned(),
        kind: AccountKind::Single,
        default_apartment: None,
    });
    if let Some(label) = args.label {
        account.label = label;
    }
    if let Some(kind) = args.kind {
        account.kind = kind.into();
    }
    if args.apartment.is_some() {
        account.default_apartment = args.apartment;
    }
    if account.kind == AccountKind::Single {
        if args.apartment.is_some() {
            return Err(CliError::Invalid(
                "--apartment vale solo con --kind appartamenti".into(),
            ));
        }
        account.default_apartment = None;
    }

    let password = ask(Secret::Password)?;
    // La WSKEY si copia dal portale: spazi e a capo attorno sono sempre un errore.
    let wskey = ask(Secret::Wskey)?.trim().to_owned();
    if password.is_empty() || wskey.is_empty() {
        return Err(CliError::Invalid(
            "password e WSKEY sono obbligatorie".into(),
        ));
    }
    let id = app
        .save_account(&account, Some(Credentials::new(password, wskey)))
        .await?;
    let done = if updating { "aggiornato" } else { "aggiunto" };
    writeln!(out, "Account {} {done} (id {id}).", account.username)?;
    note("Per provare l'accesso: `alloggiati login-check`.");
    Ok(Exit::Ok)
}

pub async fn remove(
    app: &App,
    wanted: &str,
    yes: bool,
    confirm: &mut dyn FnMut(&str) -> Result<bool>,
    out: &mut dyn Write,
) -> Result<Exit> {
    let account = find(app.store(), wanted)?;
    if !yes {
        let arrivals = app
            .store()
            .arrivals(&ArrivalFilter {
                account_id: Some(account.id),
                ..ArrivalFilter::default()
            })
            .map_err(AppError::from)?
            .len();
        let question = format!(
            "Eliminare l'account {} con le credenziali e gli arrivi salvati ({arrivals})? \
             Non si può annullare.",
            account.username
        );
        if !confirm(&question)? {
            note("Nessuna modifica.");
            return Ok(Exit::Ok);
        }
    }
    app.delete_account(account.id).await?;
    writeln!(
        out,
        "Account {} eliminato. Le ricevute PDF restano in {}.",
        account.username,
        app.receipts_dir()?.display()
    )?;
    Ok(Exit::Ok)
}

#[cfg(test)]
mod tests {
    use alloggiati_store::{Arrival, ArrivalStatus};
    use jiff::{Timestamp, civil::date};

    use super::*;
    use crate::{cli::KindArg, test_support::Bench};

    fn args(username: &str) -> AddArgs {
        AddArgs {
            username: username.into(),
            label: None,
            kind: None,
            apartment: None,
        }
    }

    fn answers(password: &str, wskey: &str) -> impl FnMut(Secret) -> Result<String> {
        move |secret| {
            Ok(match secret {
                Secret::Password => password.to_owned(),
                Secret::Wskey => wskey.to_owned(),
            })
        }
    }

    #[tokio::test]
    async fn add_update_and_list() {
        let bench = Bench::new().await;
        let mut out = Vec::new();
        let new = AddArgs {
            label: Some("Mare".into()),
            kind: Some(KindArg::Appartamenti),
            apartment: Some(0),
            ..args(" BA000001 ")
        };
        add(&bench.app, new, &mut answers(" p w ", " k1\n"), &mut out)
            .await
            .unwrap();
        // Stesso utente in minuscolo: cambia solo le credenziali.
        add(
            &bench.app,
            args("ba000001"),
            &mut answers("p2", "k2"),
            &mut out,
        )
        .await
        .unwrap();
        let messages = String::from_utf8(out).unwrap();
        assert!(messages.contains("aggiunto") && messages.contains("aggiornato"));
        assert!(!messages.contains("p2") && !messages.contains("k2"));

        let mut out = Vec::new();
        list(bench.app.store(), &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "  1  BA000001  appartamenti  Mare  [appartamento 0]\n"
        );
        // Le credenziali usate sono le ultime; gli spazi della password contano.
        bench.app.login_check(1).await.unwrap();
        let sent = bench.calls("GenerateToken").await;
        assert!(sent[0].contains("<Password>p2</Password><WsKey>k2</WsKey>"));
    }

    #[tokio::test]
    async fn add_refuses_incomplete_input() {
        let bench = Bench::new().await;
        let out = &mut Vec::new();
        let single = AddArgs {
            apartment: Some(3),
            ..args("BA1")
        };
        assert!(
            add(&bench.app, single, &mut answers("p", "k"), out)
                .await
                .is_err()
        );
        for (password, wskey) in [("", "k"), ("p", "  ")] {
            let result = add(&bench.app, args("BA1"), &mut answers(password, wskey), out).await;
            assert!(matches!(result, Err(CliError::Invalid(_))));
        }
        assert!(bench.app.store().accounts().unwrap().is_empty());
    }

    #[tokio::test]
    async fn remove_asks_first() {
        let bench = Bench::new().await;
        let id = bench.account("BA000001").await;
        bench
            .app
            .store()
            .save_arrival(&Arrival {
                id: None,
                account_id: id,
                apartment_id: None,
                guests_json: "[]".into(),
                arrival_date: date(2026, 12, 29),
                status: ArrivalStatus::Draft,
                created_at: Timestamp::now(),
                sent_at: None,
                outcome_json: None,
            })
            .unwrap();
        let out = &mut Vec::new();
        let mut asked = String::new();
        let mut no = |question: &str| {
            asked = question.to_owned();
            Ok(false)
        };
        remove(&bench.app, "ba000001", false, &mut no, out)
            .await
            .unwrap();
        assert!(asked.contains("BA000001") && asked.contains("(1)"));
        assert_eq!(bench.app.store().accounts().unwrap().len(), 1);

        let mut never = |_: &str| -> Result<bool> { panic!("conferma non richiesta") };
        remove(&bench.app, &id.to_string(), true, &mut never, out)
            .await
            .unwrap();
        assert!(bench.app.store().accounts().unwrap().is_empty());
        assert!(
            remove(&bench.app, "BA000001", true, &mut never, out)
                .await
                .is_err()
        );
    }
}
