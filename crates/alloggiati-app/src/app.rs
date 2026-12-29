//! Stato condiviso e accesso alle risorse bloccanti.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use alloggiati_api::{Client, Token};
use alloggiati_store::{
    Account, Arrival, Event, EventLevel, Store, StoreError, secrets::SecretStore,
};

use crate::{
    error::{AppError, Result},
    notify::{Notification, Notifier, NtfyNotifier},
};

/// Pausa tra due richieste di ricevute.
const RECEIPT_PAUSE: Duration = Duration::from_millis(500);

/// Punto di accesso ai casi d'uso. Clonarlo costa poco e condivide lo stato.
#[derive(Clone)]
pub struct App {
    pub(crate) inner: Arc<Inner>,
    pub(crate) receipt_pause: Duration,
}

pub(crate) struct Inner {
    pub store: Arc<Store>,
    pub secrets: Arc<dyn SecretStore>,
    pub client: Client,
    pub notifier: Arc<dyn Notifier>,
    pub data_dir: PathBuf,
    accounts: Mutex<HashMap<i64, Arc<AccountState>>>,
    /// Una sola sincronizzazione alla volta in questo processo.
    pub sync: tokio::sync::Mutex<()>,
    /// Rende atomico il leggi-modifica-scrivi dello stato di sincronizzazione.
    pub status: Mutex<()>,
}

/// Stato in memoria di un account.
#[derive(Default)]
pub(crate) struct AccountState {
    /// Invio, salvataggio ed eliminazione degli arrivi, uno alla volta.
    pub arrivals: tokio::sync::Mutex<()>,
    /// Il lock resta preso durante `GenerateToken`: chi arriva dopo usa lo stesso token.
    pub token: tokio::sync::Mutex<Option<CachedToken>>,
}

pub(crate) struct CachedToken {
    pub username: String,
    pub token: Token,
}

impl App {
    /// Crea l'app. `data_dir` contiene il lock della sincronizzazione e, se non
    /// configurata altrove, la cartella `ricevute`.
    ///
    /// L'inoltro a ntfy segue le impostazioni salvate: `notifier` riguarda solo
    /// gli altri canali.
    #[must_use]
    pub fn new(
        store: Store,
        secrets: Box<dyn SecretStore>,
        client: Client,
        notifier: Arc<dyn Notifier>,
        data_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                store: Arc::new(store),
                secrets: Arc::from(secrets),
                client,
                notifier,
                data_dir: data_dir.into(),
                accounts: Mutex::default(),
                sync: tokio::sync::Mutex::default(),
                status: Mutex::default(),
            }),
            receipt_pause: RECEIPT_PAUSE,
        }
    }

    /// Cambia la pausa tra due richieste di ricevute (predefinita 500 ms).
    #[must_use]
    pub fn with_receipt_pause(mut self, pause: Duration) -> Self {
        self.receipt_pause = pause;
        self
    }

    /// Archivio locale, per letture e impostazioni. Le chiamate sono bloccanti.
    ///
    /// Per account e arrivi usare i metodi di [`App`], che coordinano
    /// portachiavi, token e invii in corso.
    #[must_use]
    pub fn store(&self) -> &Store {
        &self.inner.store
    }

    /// Cartella dei dati.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.inner.data_dir
    }

    /// Cartella delle ricevute: quella configurata o `data_dir/ricevute`.
    pub fn receipts_dir(&self) -> Result<PathBuf> {
        let configured = self.inner.store.settings()?.receipts_dir;
        Ok(configured.unwrap_or_else(|| self.inner.data_dir.join("ricevute")))
    }

    /// Cartella dei modelli OCR, comune ad app desktop e riga di comando.
    #[must_use]
    pub fn ocr_models_dir(&self) -> PathBuf {
        self.inner.data_dir.join("modelli-ocr")
    }

    pub(crate) fn account_state(&self, id: i64) -> Arc<AccountState> {
        let mut accounts = self
            .inner
            .accounts
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Arc::clone(accounts.entry(id).or_default())
    }

    /// Esegue un'operazione bloccante fuori dal runtime asincrono.
    pub(crate) async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&App) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let app = self.clone();
        tokio::task::spawn_blocking(move || work(&app))
            .await
            .map_err(|_| AppError::Interrupted)?
    }

    /// Come [`App::blocking`], per una singola operazione sull'archivio.
    pub(crate) async fn db<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Store) -> std::result::Result<T, StoreError> + Send + 'static,
    ) -> Result<T> {
        self.blocking(move |app| Ok(work(&app.inner.store)?)).await
    }

    pub(crate) async fn load_account(&self, id: i64) -> Result<Account> {
        self.db(move |s| s.account(id))
            .await?
            .ok_or(AppError::AccountNotFound(id))
    }

    pub(crate) async fn load_arrival(&self, id: i64) -> Result<Arrival> {
        self.db(move |s| s.arrival(id))
            .await?
            .ok_or(AppError::ArrivalNotFound(id))
    }

    /// Aggiunge una voce al registro; un fallimento non blocca l'operazione in corso.
    pub(crate) async fn log(
        &self,
        level: EventLevel,
        kind: &'static str,
        account_id: i64,
        message: String,
    ) {
        let event = Event::new(level, kind, Some(account_id), message);
        if let Err(error) = self.db(move |s| s.log_event(&event)).await {
            tracing::warn!(%error, "evento non registrato");
        }
    }

    /// Notifica locale e, se configurato, inoltro del testo generico a ntfy.
    pub(crate) async fn notify(&self, notification: Notification) {
        self.inner.notifier.notify(notification.clone());
        let ntfy = self
            .db(|s| s.settings())
            .await
            .ok()
            .and_then(|s| NtfyNotifier::from_settings(&s));
        match ntfy {
            None => {}
            Some(Err(error)) => tracing::warn!(%error, "ntfy non configurato correttamente"),
            Some(Ok(ntfy)) => {
                if let Err(error) = ntfy.send(notification.kind).await {
                    tracing::warn!(%error, "inoltro a ntfy non riuscito");
                }
            }
        }
    }
}
