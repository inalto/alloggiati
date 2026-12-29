//! Account, credenziali e appartamenti.

use alloggiati_app::{Apartment, LoginInfo};
use alloggiati_store::{Account, AccountKind, secrets::Credentials};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use tauri::State;

use crate::{
    backend::Backend,
    error::{UiError, UiResult},
};

/// Password e WSKEY scritte dall'utente. Non tornano mai all'interfaccia.
#[derive(Deserialize)]
pub struct CredentialsInput {
    password: SecretString,
    wskey: SecretString,
}

impl CredentialsInput {
    fn checked(self) -> UiResult<Credentials> {
        // La WSKEY si copia dal portale: gli spazi attorno sono sempre un errore.
        let wskey = self.wskey.expose_secret().trim();
        if self.password.expose_secret().is_empty() || wskey.is_empty() {
            return Err(UiError::invalid("Inserisci sia la password sia la WSKEY"));
        }
        Ok(Credentials {
            wskey: SecretString::from(wskey),
            password: self.password,
        })
    }
}

#[tauri::command]
pub async fn list_accounts(backend: State<'_, Backend>) -> UiResult<Vec<Account>> {
    backend.blocking(|app| Ok(app.store().accounts()?)).await
}

/// `id` 0 crea l'account, e in quel caso le credenziali sono obbligatorie.
/// Senza credenziali restano quelle già salvate.
#[tauri::command]
pub async fn save_account(
    backend: State<'_, Backend>,
    account: Account,
    credentials: Option<CredentialsInput>,
) -> UiResult<Account> {
    let credentials = credentials.map(CredentialsInput::checked).transpose()?;
    if account.id == 0 && credentials.is_none() {
        return Err(UiError::invalid("Inserisci la password e la WSKEY"));
    }
    let mut account = normalized(account)?;
    let (id, username) = (account.id, account.username.clone());
    let duplicate = backend
        .blocking(move |app| {
            let accounts = app.store().accounts()?;
            Ok(accounts
                .iter()
                .any(|a| a.id != id && a.username.eq_ignore_ascii_case(&username)))
        })
        .await?;
    if duplicate {
        return Err(UiError::invalid(format!(
            "Esiste già un account con l'utente {}",
            account.username
        )));
    }
    account.id = backend.app()?.save_account(&account, credentials).await?;
    Ok(account)
}

fn normalized(mut account: Account) -> UiResult<Account> {
    account.username = account.username.trim().to_owned();
    if account.username.is_empty() {
        return Err(UiError::invalid("Inserisci il nome utente"));
    }
    account.label = account.label.trim().to_owned();
    if account.label.is_empty() {
        account.label.clone_from(&account.username);
    }
    if account.kind == AccountKind::Single {
        account.default_apartment = None;
    }
    Ok(account)
}

#[tauri::command]
pub async fn delete_account(backend: State<'_, Backend>, account_id: i64) -> UiResult<bool> {
    Ok(backend.app()?.delete_account(account_id).await?)
}

#[tauri::command]
pub async fn login_check(backend: State<'_, Backend>, account_id: i64) -> UiResult<LoginInfo> {
    Ok(backend.app()?.login_check(account_id).await?)
}

/// Ultimo elenco scaricato, senza rete.
#[tauri::command]
pub async fn list_apartments(
    backend: State<'_, Backend>,
    account_id: i64,
) -> UiResult<Vec<Apartment>> {
    backend
        .blocking(move |app| Ok(app.apartments(account_id)?))
        .await
}

#[tauri::command]
pub async fn refresh_apartments(
    backend: State<'_, Backend>,
    account_id: i64,
) -> UiResult<Vec<Apartment>> {
    Ok(backend.app()?.refresh_apartments(account_id).await?)
}
