//! Scaricamento delle ricevute degli ultimi 30 giorni.

use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions, TryLockError},
    path::Path,
    sync::PoisonError,
};

use alloggiati_api::{ApiError, ErrorKind};
use alloggiati_store::{
    Account, ArrivalFilter, ArrivalStatus, EventLevel, ReceiptState, Store, receipt_path,
    write_atomic,
};
use jiff::{Timestamp, ToSpan, ZonedDateTime, civil::Date};
use serde::{Deserialize, Serialize};

use crate::{
    app::App,
    clock::{TIME_ZONE, italian, rome_date},
    error::{AppError, Result},
    notify::{Notification, NotificationKind},
};

/// Giorni per cui il servizio rende disponibili le ricevute, oggi escluso.
pub(crate) const WINDOW_DAYS: i32 = 30;
/// Dopo tanti giorni di fila senza risposta si rinuncia fino al giro successivo.
const MAX_NETWORK_FAILURES: u32 = 2;
/// Dopo questi giorni un arrivo mai inviato perde i dati degli ospiti: non si può più
/// inviare da due giorni dopo l'arrivo, il resto serve a comunicarlo in ritardo.
const UNSENT_DAYS: i32 = 7;
const LOCK_FILE: &str = "sync.lock";

/// Esito della richiesta di un giorno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DayOutcome {
    Downloaded,
    NoSubmissions,
    /// La ricevuta di ieri può non essere ancora stata emessa.
    NotReady,
    Failed,
}

/// Giorno richiesto durante una sincronizzazione.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncDay {
    pub date: Date,
    pub outcome: DayOutcome,
    pub message: Option<String>,
}

/// Riepilogo di una sincronizzazione; `days` contiene solo i giorni richiesti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub account_id: i64,
    pub from: Date,
    pub to: Date,
    pub days: Vec<SyncDay>,
    pub downloaded: usize,
    pub failed: usize,
    /// Arrivi i cui dati personali sono stati cancellati.
    pub purged: usize,
    /// Falso se il servizio non era raggiungibile: conviene riprovare più tardi.
    pub complete: bool,
}

impl SyncReport {
    fn push(&mut self, date: Date, outcome: DayOutcome, message: Option<String>) {
        match outcome {
            DayOutcome::Downloaded => self.downloaded += 1,
            DayOutcome::Failed => self.failed += 1,
            DayOutcome::NoSubmissions | DayOutcome::NotReady => {}
        }
        self.days.push(SyncDay {
            date,
            outcome,
            message,
        });
    }

    fn last_failure(&self) -> Option<String> {
        self.days
            .iter()
            .rev()
            .find(|d| d.outcome == DayOutcome::Failed)
            .and_then(|d| d.message.clone())
    }
}

/// Stato della sincronizzazione di un account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncStatus {
    /// Credenziali rifiutate: sospesa finché non vengono salvate di nuovo o verificate.
    pub paused: bool,
    pub last_attempt: Option<Timestamp>,
    pub last_success: Option<Timestamp>,
    /// Ultimo problema, vuoto dopo una sincronizzazione completa.
    pub last_error: Option<String>,
}

fn status_key(account_id: i64) -> String {
    format!("sync:{account_id}")
}

impl App {
    /// Stato della sincronizzazione di un account.
    pub fn sync_status(&self, account_id: i64) -> Result<SyncStatus> {
        Ok(self
            .inner
            .store
            .value(&status_key(account_id))?
            .unwrap_or_default())
    }

    pub(crate) async fn update_sync_status<T: Send + 'static>(
        &self,
        account_id: i64,
        change: impl FnOnce(&mut SyncStatus) -> T + Send + 'static,
    ) -> Result<T> {
        self.blocking(move |app| {
            let _guard = app
                .inner
                .status
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mut status = app.sync_status(account_id)?;
            let result = change(&mut status);
            app.inner
                .store
                .set_value(&status_key(account_id), &status)?;
            Ok(result)
        })
        .await
    }

    /// Scarica le ricevute mancanti da `today - 30` a ieri. Ripeterla non ha effetti.
    ///
    /// `today` va calcolato nel fuso italiano. Problemi di un singolo giorno
    /// finiscono nel riepilogo; un errore di credenziali interrompe tutto,
    /// sospende la sincronizzazione dell'account e avvisa una volta sola.
    pub async fn sync_receipts(&self, account_id: i64, today: Date) -> Result<SyncReport> {
        let account = self.load_account(account_id).await?;
        let _local = self.inner.sync.lock().await;
        let _file = self.blocking(|app| lock_file(&app.inner.data_dir)).await?;
        // Dopo l'attesa: un'altra sincronizzazione può averla sospesa.
        if self
            .blocking(move |app| app.sync_status(account_id))
            .await?
            .paused
        {
            return Err(AppError::SyncPaused);
        }
        let mut report = SyncReport {
            account_id,
            from: today.checked_sub(WINDOW_DAYS.days())?,
            to: today.yesterday()?,
            days: Vec::new(),
            downloaded: 0,
            failed: 0,
            purged: 0,
            complete: true,
        };
        let mut result = self.download_receipts(&account, &mut report).await;
        if report.downloaded > 0 {
            self.receipts_downloaded(&account, &report).await;
        }
        if result.is_ok() {
            result = self
                .purge_guests(today)
                .await
                .map(|purged| report.purged = purged);
        }
        self.close_sync(account_id, &report, result.as_ref().err())
            .await?;
        result.map(|()| report)
    }

    /// Sincronizza tutti gli account, uno dopo l'altro.
    ///
    /// Se non è leggibile nemmeno l'elenco degli account c'è un solo elemento, con id 0.
    pub async fn sync_all(&self) -> Vec<(i64, Result<SyncReport>)> {
        let prepared = async {
            let today = rome_date(Timestamp::now())?;
            Ok((today, self.db(|s| s.accounts()).await?))
        };
        let (today, accounts) = match prepared.await {
            Ok(prepared) => prepared,
            Err(error) => return vec![(0, Err(error))],
        };
        let mut results = Vec::with_capacity(accounts.len());
        for account in accounts {
            results.push((account.id, self.sync_receipts(account.id, today).await));
        }
        results
    }

    /// Vero se la sincronizzazione automatica è attiva, l'ora prevista è passata e
    /// almeno un account non sospeso non è stato sincronizzato da allora.
    ///
    /// Una sincronizzazione fatta prima dell'ora prevista (per esempio dopo
    /// mezzanotte) non conta: la ricevuta di ieri poteva mancare ancora.
    pub fn sync_due(&self, now: ZonedDateTime) -> bool {
        self.try_sync_due(&now).unwrap_or_else(|error| {
            tracing::warn!(%error, "pianificazione della sincronizzazione non leggibile");
            false
        })
    }

    fn try_sync_due(&self, now: &ZonedDateTime) -> Result<bool> {
        let settings = self.inner.store.settings()?;
        if !settings.auto_sync {
            return Ok(false);
        }
        let hour = i8::try_from(settings.sync_hour).unwrap_or(0).clamp(0, 23);
        let scheduled = now
            .in_tz(TIME_ZONE)?
            .date()
            .at(hour, 0, 0, 0)
            .in_tz(TIME_ZONE)?
            .timestamp();
        let now = now.timestamp();
        if now < scheduled {
            return Ok(false);
        }
        for account in self.inner.store.accounts()? {
            let status = self.sync_status(account.id)?;
            // Un successo "futuro" indica che l'orologio è stato corretto.
            let up_to_date = status
                .last_success
                .is_some_and(|t| t >= scheduled && t <= now);
            if !status.paused && !up_to_date {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn download_receipts(&self, account: &Account, report: &mut SyncReport) -> Result<()> {
        let dir = self.blocking(App::receipts_dir).await?;
        let missing = {
            let (account, dir) = (account.clone(), dir.clone());
            let (from, to) = (report.from, report.to);
            self.blocking(move |app| missing_days(&app.inner.store, &account, &dir, from, to))
                .await?
        };
        let client = &self.inner.client;
        let mut network_failures = 0;
        for (position, date) in missing.into_iter().enumerate() {
            if position > 0 {
                tokio::time::sleep(self.receipt_pause).await;
            }
            let response = self
                .with_token(account, |s| async move {
                    client.receipt(&s.username, &s.token, date).await
                })
                .await?;
            let unreachable = matches!(
                response,
                Err(ApiError::Network(_) | ApiError::Timeout | ApiError::Http(_))
            );
            network_failures = if unreachable { network_failures + 1 } else { 0 };
            let mut stop = network_failures >= MAX_NETWORK_FAILURES;
            report.complete &= !unreachable;
            match response {
                Ok(pdf) => {
                    let path = receipt_path(&dir, &account.username, date);
                    let account_id = account.id;
                    self.blocking(move |app| {
                        write_atomic(&path, &pdf).map_err(|source| AppError::Io {
                            path: path.clone(),
                            source,
                        })?;
                        Ok(app.inner.store.set_receipt_state(
                            account_id,
                            date,
                            ReceiptState::Downloaded,
                            Some(&path),
                        )?)
                    })
                    .await?;
                    report.push(date, DayOutcome::Downloaded, None);
                }
                Err(ApiError::EmptyReceipt) => {
                    self.no_receipt(report, date, None).await?;
                }
                Err(ApiError::Service(e)) if e.kind() == ErrorKind::Receipt => {
                    let detail = Some(e.detail).filter(|d| !d.is_empty());
                    self.no_receipt(report, date, detail).await?;
                }
                Err(ApiError::Service(e))
                    if matches!(e.kind(), ErrorKind::Credentials | ErrorKind::TokenInvalid) =>
                {
                    let error = AppError::from(ApiError::Service(e));
                    if error.needs_credentials() {
                        self.pause_sync(account.id, &error).await?;
                    }
                    return Err(error);
                }
                Err(error) => {
                    if matches!(&error, ApiError::Service(e) if e.kind() == ErrorKind::Maintenance)
                    {
                        report.complete = false;
                        stop = true;
                    }
                    self.set_day(account.id, date, ReceiptState::Error).await?;
                    report.push(date, DayOutcome::Failed, Some(error.to_string()));
                }
            }
            if stop {
                break;
            }
        }
        Ok(())
    }

    /// Nessuna ricevuta: per ieri può solo essere presto, prima significa nessun invio.
    async fn no_receipt(
        &self,
        report: &mut SyncReport,
        date: Date,
        detail: Option<String>,
    ) -> Result<()> {
        let outcome = if date == report.to {
            DayOutcome::NotReady
        } else {
            self.set_day(report.account_id, date, ReceiptState::NoSubmissions)
                .await?;
            DayOutcome::NoSubmissions
        };
        report.push(date, outcome, detail);
        Ok(())
    }

    async fn set_day(&self, account_id: i64, date: Date, state: ReceiptState) -> Result<()> {
        self.db(move |s| s.set_receipt_state(account_id, date, state, None))
            .await
    }

    async fn receipts_downloaded(&self, account: &Account, report: &SyncReport) {
        let mut days = report
            .days
            .iter()
            .filter(|d| d.outcome == DayOutcome::Downloaded);
        let text = match (days.next(), report.downloaded) {
            (Some(day), 1) => format!("Ricevuta del {} scaricata.", italian(day.date)),
            (_, n) => format!("{n} ricevute scaricate."),
        };
        self.log(EventLevel::Info, "sync", account.id, text.clone())
            .await;
        if self
            .db(|s| s.settings())
            .await
            .is_ok_and(|s| s.notify_receipts)
        {
            self.notify(Notification::new(
                NotificationKind::ReceiptsDownloaded,
                "Ricevute Alloggiati",
                text,
            ))
            .await;
        }
    }

    /// Registra l'esito e avvisa se servono nuove credenziali.
    async fn close_sync(
        &self,
        account_id: i64,
        report: &SyncReport,
        error: Option<&AppError>,
    ) -> Result<()> {
        let problem = error
            .map(ToString::to_string)
            .or_else(|| report.last_failure());
        let success = error.is_none() && report.complete;
        let last_error = problem.clone();
        let is_new = self
            .update_sync_status(account_id, move |s| {
                let now = Timestamp::now();
                s.last_attempt = Some(now);
                if success {
                    s.last_success = Some(now);
                }
                let is_new = s.last_error != last_error;
                s.last_error = last_error;
                is_new
            })
            .await?;
        if error.is_some_and(AppError::needs_credentials) {
            // Qui si arriva una volta sola: poi la sincronizzazione è sospesa.
            self.notify(Notification::new(
                NotificationKind::CredentialsRejected,
                "Accesso ad Alloggiati Web non riuscito",
                "Le ricevute non vengono più scaricate: aggiorna password e WSKEY nelle impostazioni.",
            ))
            .await;
        } else if let Some(problem) = problem.filter(|_| is_new) {
            // Lo stesso problema a ogni tentativo riempirebbe il registro.
            self.log(EventLevel::Warning, "sync", account_id, problem)
                .await;
        }
        Ok(())
    }

    /// Se le impostazioni lo prevedono, cancella i dati degli ospiti già coperti da
    /// ricevuta e quelli degli arrivi mai inviati, una settimana dopo la data di arrivo.
    ///
    /// Non usa la rete. Va chiamata anche quando le ricevute non si scaricano.
    pub async fn purge_guests(&self, today: Date) -> Result<usize> {
        self.blocking(move |app| {
            let store = &app.inner.store;
            if !store.settings()?.purge_after_receipt {
                return Ok(0);
            }
            let covered = store.purge_guest_data(purge_limit(store, today)?)?;
            let unsent = store.purge_unsent_guests(today.checked_sub(UNSENT_DAYS.days())?)?;
            Ok(covered + unsent)
        })
        .await
    }
}

/// Lock tra processi, rilasciato alla chiusura del file.
fn lock_file(data_dir: &Path) -> Result<File> {
    let path = data_dir.join(LOCK_FILE);
    let opened = fs::create_dir_all(data_dir).and_then(|()| {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
    });
    let io_error = |source| AppError::Io {
        path: path.clone(),
        source,
    };
    let file = opened.map_err(io_error)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(AppError::SyncInProgress),
        Err(TryLockError::Error(source)) => Err(io_error(source)),
    }
}

/// Giorni di invio di un account secondo il registro locale, da `from` in poi.
pub(crate) fn submission_days(
    store: &Store,
    account_id: i64,
    from: Date,
    statuses: &[ArrivalStatus],
) -> Result<HashSet<Date>> {
    let filter = ArrivalFilter {
        account_id: Some(account_id),
        statuses: statuses.to_vec(),
        // Si invia al massimo il giorno dopo l'arrivo; un giorno in più per margine.
        arrival_from: Some(from.checked_sub(2.days())?),
        ..ArrivalFilter::default()
    };
    let mut days = HashSet::new();
    for arrival in store.arrivals(&filter)? {
        if let Some(sent_at) = arrival.sent_at {
            days.insert(rome_date(sent_at)?);
        }
    }
    days.retain(|day| *day >= from);
    Ok(days)
}

/// Giorni da richiedere, dal più vecchio: è il primo a uscire dalla finestra.
fn missing_days(
    store: &Store,
    account: &Account,
    dir: &Path,
    from: Date,
    to: Date,
) -> Result<Vec<Date>> {
    let submissions = submission_days(
        store,
        account.id,
        from,
        &[
            ArrivalStatus::Sent,
            ArrivalStatus::PartiallySent,
            ArrivalStatus::Uncertain,
        ],
    )?;
    let receipts = store.receipts(account.id)?;
    let mut missing = Vec::new();
    for date in from.series(1.day()).take_while(|d| *d <= to) {
        let needed = match receipts.iter().find(|r| r.date == date) {
            None => true,
            Some(row) => match row.state {
                ReceiptState::Error => true,
                ReceiptState::NoSubmissions => submissions.contains(&date),
                ReceiptState::Downloaded if row.path.as_ref().is_some_and(|p| p.is_file()) => false,
                ReceiptState::Downloaded => {
                    // La cartella può essere stata spostata; altrimenti il file è perso.
                    let path = receipt_path(dir, &account.username, date);
                    let found = path.is_file();
                    if found {
                        store.set_receipt_state(
                            account.id,
                            date,
                            ReceiptState::Downloaded,
                            Some(&path),
                        )?;
                    }
                    !found
                }
            },
        };
        if needed {
            missing.push(date);
        }
    }
    Ok(missing)
}

/// Primo giorno di invio ancora senza ricevuta fra tutti gli account, o oggi.
///
/// I giorni usciti dalla finestra non lo spostano: quella ricevuta è stata
/// comunque emessa e i dati non si possono conservare oltre.
fn purge_limit(store: &Store, today: Date) -> Result<Date> {
    let from = today.checked_sub(WINDOW_DAYS.days())?;
    let mut limit = today;
    for account in store.accounts()? {
        let days = submission_days(
            store,
            account.id,
            from,
            &[ArrivalStatus::Sent, ArrivalStatus::PartiallySent],
        )?;
        for day in days {
            if day < limit
                && store.receipt_state(account.id, day)? != Some(ReceiptState::Downloaded)
            {
                limit = day;
            }
        }
    }
    Ok(limit)
}
