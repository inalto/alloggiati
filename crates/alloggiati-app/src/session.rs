//! Token di sessione: cache, rinnovo e verifica dell'accesso.

use std::fmt;

use alloggiati_api::{ApiError, ErrorKind, Token};
use alloggiati_store::{Account, EventLevel};
use jiff::{SignedDuration, Timestamp};
use secrecy::ExposeSecret;
use serde::Serialize;

use crate::{
    app::{App, CachedToken},
    error::{AppError, Result},
};

/// Un token viene rinnovato quando gli resta meno di questo tempo.
const EXPIRY_MARGIN: SignedDuration = SignedDuration::from_mins(5);

/// Sessione valida. Il token non compare né in `Debug` né in JSON.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub username: String,
    pub expires: Timestamp,
    #[serde(skip)]
    pub token: String,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("username", &self.username)
            .field("expires", &self.expires)
            .finish_non_exhaustive()
    }
}

/// Esito positivo della verifica di accesso.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginInfo {
    pub username: String,
    /// Scadenza del token ottenuto.
    pub expires: Timestamp,
}

impl App {
    /// Verifica le credenziali salvate con un token nuovo (`GenerateToken` e
    /// `Authentication_Test`). Se funzionano riattiva la sincronizzazione sospesa.
    pub async fn login_check(&self, account_id: i64) -> Result<LoginInfo> {
        let account = self.load_account(account_id).await?;
        *self.account_state(account_id).token.lock().await = None;
        self.with_token(&account, |s| async move {
            self.inner
                .client
                .authentication_test(&s.username, &s.token)
                .await
        })
        .await??;
        let session = self.session_for(&account).await?;
        self.update_sync_status(account_id, |s| s.paused = false)
            .await?;
        Ok(LoginInfo {
            username: session.username,
            expires: session.expires,
        })
    }

    /// Sessione dell'account: token in cache fino a 5 minuti dalla scadenza.
    ///
    /// Il servizio può comunque rifiutarlo (codice 9): i casi d'uso di [`App`]
    /// in quel caso lo rigenerano una volta sola.
    pub async fn session(&self, account_id: i64) -> Result<Session> {
        let account = self.load_account(account_id).await?;
        self.session_for(&account).await
    }

    pub(crate) async fn session_for(&self, account: &Account) -> Result<Session> {
        let state = self.account_state(account.id);
        let mut cached = state.token.lock().await;
        if let Some(c) = &*cached
            && c.username == account.username
            && c.token.expires.duration_since(Timestamp::now()) > EXPIRY_MARGIN
        {
            return Ok(session(&c.username, &c.token));
        }
        *cached = None;
        match self.new_token(&account.username).await {
            Ok(token) => {
                let session = session(&account.username, &token);
                *cached = Some(CachedToken {
                    username: account.username.clone(),
                    token,
                });
                Ok(session)
            }
            Err(error) => {
                // Con il lock ancora preso: credenziali salvate nel frattempo
                // riattivano la sincronizzazione dopo questa sospensione.
                if error.needs_credentials() {
                    self.pause_sync(account.id, &error).await?;
                }
                Err(error)
            }
        }
    }

    async fn new_token(&self, username: &str) -> Result<Token> {
        let user = username.to_owned();
        let credentials = self
            .blocking(move |app| Ok(app.inner.secrets.get(&user)?))
            .await?
            .ok_or_else(|| AppError::MissingCredentials {
                username: username.to_owned(),
            })?;
        Ok(self
            .inner
            .client
            .generate_token(
                username,
                credentials.password.expose_secret(),
                credentials.wskey.expose_secret(),
            )
            .await?)
    }

    pub(crate) async fn pause_sync(&self, account_id: i64, error: &AppError) -> Result<()> {
        let was_paused = self
            .update_sync_status(account_id, |s| std::mem::replace(&mut s.paused, true))
            .await?;
        if !was_paused {
            self.log(
                EventLevel::Error,
                "credentials",
                account_id,
                format!("Sincronizzazione sospesa. {error}"),
            )
            .await;
        }
        Ok(())
    }

    /// Dimentica il token e riattiva la sincronizzazione, dopo un cambio di credenziali.
    pub(crate) async fn reset_session(&self, account_id: i64) -> Result<()> {
        let state = self.account_state(account_id);
        let mut cached = state.token.lock().await;
        *cached = None;
        self.update_sync_status(account_id, |s| s.paused = false)
            .await
    }

    /// Esegue `call` con un token valido, rigenerandolo una sola volta sul codice 9.
    ///
    /// L'errore esterno riguarda la sessione: l'ultima chiamata non è partita, o è
    /// stata rifiutata per il token. Quello interno è l'esito della chiamata.
    pub(crate) async fn with_token<T, Fut>(
        &self,
        account: &Account,
        call: impl Fn(Session) -> Fut,
    ) -> Result<std::result::Result<T, ApiError>>
    where
        Fut: Future<Output = std::result::Result<T, ApiError>>,
    {
        let session = self.session_for(account).await?;
        let refused = session.token.clone();
        match call(session).await {
            Err(ApiError::Service(e)) if e.kind() == ErrorKind::TokenInvalid => {
                self.forget_token(account.id, &refused).await;
                let session = self.session_for(account).await?;
                Ok(call(session).await)
            }
            result => Ok(result),
        }
    }

    /// Scarta il token rifiutato, se non è già stato sostituito da un'altra chiamata.
    async fn forget_token(&self, account_id: i64, refused: &str) {
        let state = self.account_state(account_id);
        let mut cached = state.token.lock().await;
        if cached.as_ref().is_some_and(|c| c.token.token == refused) {
            *cached = None;
        }
    }
}

fn session(username: &str, token: &Token) -> Session {
    Session {
        username: username.to_owned(),
        expires: token.expires,
        token: token.token.clone(),
    }
}
