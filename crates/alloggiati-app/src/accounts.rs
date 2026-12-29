//! Account e credenziali: tiene allineati archivio, portachiavi e token.

use alloggiati_store::{Account, Store, secrets::Credentials};

use crate::{
    app::App,
    error::{AppError, Result},
};

impl App {
    /// Salva l'account (`id == 0` lo crea) e ne restituisce l'id.
    ///
    /// Con `credentials` le registra nel portachiavi e riattiva la
    /// sincronizzazione. Se cambia il nome utente quelle esistenti lo seguono.
    /// Se il portachiavi rifiuta, l'account torna com'era.
    pub async fn save_account(
        &self,
        account: &Account,
        credentials: Option<Credentials>,
    ) -> Result<i64> {
        let account = account.clone();
        let (id, session_changed) = self
            .blocking(move |app| {
                let store = &app.inner.store;
                let previous = match account.id {
                    0 => None,
                    id => Some(store.account(id)?.ok_or(AppError::AccountNotFound(id))?),
                };
                let id = store.upsert_account(&account)?;
                store_credentials(app, &account, previous.as_ref(), credentials)
                    .inspect_err(|_| restore(store, id, previous.as_ref()))
                    .map(|changed| (id, changed))
            })
            .await?;
        if session_changed {
            self.reset_session(id).await?;
        }
        Ok(id)
    }

    /// Elimina l'account con arrivi, stato delle ricevute e credenziali.
    /// I PDF già scaricati restano su disco. `false` se non esisteva.
    pub async fn delete_account(&self, account_id: i64) -> Result<bool> {
        let state = self.account_state(account_id);
        let _guard = state.arrivals.lock().await;
        let deleted = self
            .blocking(move |app| {
                let Some(account) = app.inner.store.account(account_id)? else {
                    return Ok(false);
                };
                app.inner.secrets.delete(&account.username)?;
                Ok(app.inner.store.delete_account(account_id)?)
            })
            .await?;
        *state.token.lock().await = None;
        Ok(deleted)
    }
}

/// Aggiorna il portachiavi; restituisce se il token in uso non vale più.
fn store_credentials(
    app: &App,
    account: &Account,
    previous: Option<&Account>,
    credentials: Option<Credentials>,
) -> Result<bool> {
    let secrets = &app.inner.secrets;
    let old_username = previous
        .map(|p| p.username.as_str())
        .filter(|old| *old != account.username);
    let credentials = match (credentials, old_username) {
        (Some(new), _) => Some(new),
        (None, Some(old)) => secrets.get(old)?,
        (None, None) => return Ok(false),
    };
    if let Some(credentials) = credentials {
        secrets.set(&account.username, &credentials)?;
    }
    if let Some(old) = old_username
        && let Err(error) = remove_old(app, old, &account.username)
    {
        // Le nuove credenziali sono già a posto: resta solo una voce inutilizzata.
        tracing::warn!(%error, "credenziali del vecchio nome utente non eliminate");
    }
    Ok(true)
}

/// Alcuni portachiavi (Windows) non distinguono le maiuscole: in quel caso la
/// voce vecchia è quella nuova e non va cancellata.
fn remove_old(app: &App, old: &str, new: &str) -> Result<()> {
    if !old.eq_ignore_ascii_case(new) {
        app.inner.secrets.delete(old)?;
    }
    Ok(())
}

fn restore(store: &Store, id: i64, previous: Option<&Account>) {
    let result = match previous {
        Some(account) => store.upsert_account(account).map(drop),
        None => store.delete_account(id).map(drop),
    };
    if let Err(error) = result {
        tracing::error!(%error, "account non ripristinato dopo un errore del portachiavi");
    }
}
