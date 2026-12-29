//! Invio delle schedine: controllo locale, `Test`, `Send`.

use alloggiati_api::{ApiError, BatchOutcome, ServiceError};
use alloggiati_domain::build_records;
use alloggiati_store::{Account, AccountKind, Arrival, ArrivalStatus, EventLevel};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{
    app::App,
    clock::today_in_rome,
    error::{AppError, Result},
    guests::{check_guests, ensure_same_account, ensure_sendable, stored_guests, to_json},
};

const CHECK_PORTAL: &str =
    "Controlla \"Analisi Invii\" sul portale, in giornata, prima di inviare di nuovo.";

/// Cosa fare delle schedine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SubmitMode {
    /// Solo verifica: nulla viene acquisito.
    TestOnly,
    /// Verifica e, se tutte le schedine sono corrette, invio.
    TestThenSend,
}

/// Ultima fase raggiunta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SubmitStage {
    Test,
    Send,
}

/// Esito di una schedina.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowReport {
    /// Posizione dell'ospite nell'arrivo, da 0.
    pub index: usize,
    pub ok: bool,
    /// Testo per l'utente, presente se `ok` è falso.
    pub message: Option<String>,
    pub error: Option<ServiceError>,
}

/// Esito di un invio o di una verifica, salvato anche in `outcome_json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitReport {
    pub arrival_id: i64,
    pub at: Timestamp,
    /// [`SubmitStage::Send`] solo se l'invio è partito.
    pub stage: SubmitStage,
    /// Stato dell'arrivo dopo l'operazione.
    pub status: ArrivalStatus,
    /// Vero se tutte le schedine sono state accettate nella fase raggiunta.
    pub all_accepted: bool,
    /// Vuoto se il servizio non ha dato un esito per riga.
    pub rows: Vec<RowReport>,
    /// Problema dell'intera operazione, per l'utente.
    pub error: Option<String>,
    /// Bozza creata con le sole schedine scartate.
    pub resubmission: Option<i64>,
}

impl App {
    /// Verifica un arrivo e, con [`SubmitMode::TestThenSend`], lo invia.
    ///
    /// L'invio parte solo se `Test` accetta tutte le schedine e non viene mai
    /// ripetuto in automatico, salvo una volta se il token è rifiutato (in quel
    /// caso nulla è stato acquisito). Se l'esito non è certo l'arrivo diventa
    /// [`ArrivalStatus::Uncertain`]: lo è già prima della chiamata, così una
    /// chiusura improvvisa dell'app non lo riporta a bozza.
    ///
    /// Un `Err` significa sempre che lo stato registrato non indica un invio
    /// riuscito; se riguarda l'archivio controllare lo stato dell'arrivo.
    pub async fn submit_arrival(&self, arrival_id: i64, mode: SubmitMode) -> Result<SubmitReport> {
        let account_id = self.load_arrival(arrival_id).await?.account_id;
        let state = self.account_state(account_id);
        let _guard = state.arrivals.lock().await;
        // Riletto con il lock preso: un doppio tocco trova l'arrivo già inviato.
        let arrival = self.load_arrival(arrival_id).await?;
        ensure_same_account(&arrival, account_id)?;
        ensure_sendable(&arrival)?;
        let account = self.load_account(account_id).await?;
        let apartment = apartment_for(&account, &arrival)?;
        let guests = check_guests(
            &stored_guests(&arrival)?,
            arrival.arrival_date,
            today_in_rome()?,
        )
        .map_err(|issues| AppError::Validation { issues })?;
        let records = build_records(&guests)?;
        let records = records.as_slice();
        let client = &self.inner.client;

        let test = self
            .with_token(&account, |s| async move {
                client.test(&s.username, &s.token, records, apartment).await
            })
            .await??;
        ensure_consistent(&test)?;
        let mut report = SubmitReport {
            arrival_id,
            at: Timestamp::now(),
            stage: SubmitStage::Test,
            status: arrival.status,
            all_accepted: false,
            rows: Vec::new(),
            error: None,
            resubmission: None,
        };
        report.set_rows(test);
        if mode == SubmitMode::TestOnly || !report.all_accepted {
            if mode == SubmitMode::TestThenSend {
                report.status = ArrivalStatus::Failed;
            }
            self.record(&report).await?;
            self.log_submission(account_id, &report).await;
            return Ok(report);
        }

        report = SubmitReport {
            at: Timestamp::now(),
            stage: SubmitStage::Send,
            status: ArrivalStatus::Uncertain,
            all_accepted: false,
            rows: Vec::new(),
            error: Some(format!(
                "Invio interrotto prima della risposta. {CHECK_PORTAL}"
            )),
            ..report
        };
        self.record(&report).await?;
        let sent = self
            .with_token(&account, |s| async move {
                client.send(&s.username, &s.token, records, apartment).await
            })
            .await;
        report.error = None;
        match sent {
            // Nulla è stato acquisito: l'arrivo torna com'era.
            Err(error) => {
                self.revert(&arrival).await?;
                return Err(error);
            }
            Ok(Err(error @ ApiError::InvalidRequest(_))) => {
                self.revert(&arrival).await?;
                return Err(error.into());
            }
            Ok(Ok(outcome)) => match ensure_consistent(&outcome) {
                Ok(()) => {
                    report.set_rows(outcome);
                    report.status = match report.rows.iter().filter(|r| r.ok).count() {
                        0 => ArrivalStatus::Failed,
                        _ if report.all_accepted => ArrivalStatus::Sent,
                        _ => ArrivalStatus::PartiallySent,
                    };
                }
                Err(error) => {
                    report.set_rows(outcome);
                    report.all_accepted = false;
                    report.error = Some(format!("{error}. {CHECK_PORTAL}"));
                }
            },
            Ok(Err(ApiError::Service(e))) if is_refusal(&e) => {
                report.status = ArrivalStatus::Failed;
                report.error = Some(ApiError::Service(e).to_string());
            }
            Ok(Err(error)) => report.error = Some(format!("{error}. {CHECK_PORTAL}")),
        }
        self.record(&report).await?;
        self.log_submission(account_id, &report).await;
        Ok(report)
    }

    /// Chiude un esito incerto dopo il controllo sul portale: `sent` se le
    /// schedine risultano acquisite, altrimenti l'arrivo torna bozza.
    pub async fn resolve_uncertain(&self, arrival_id: i64, sent: bool) -> Result<()> {
        let account_id = self.load_arrival(arrival_id).await?.account_id;
        let state = self.account_state(account_id);
        let _guard = state.arrivals.lock().await;
        let arrival = self.load_arrival(arrival_id).await?;
        ensure_same_account(&arrival, account_id)?;
        if arrival.status != ArrivalStatus::Uncertain {
            return Err(AppError::Invalid(
                "L'esito di questo arrivo è già noto".into(),
            ));
        }
        let status = if sent {
            ArrivalStatus::Sent
        } else {
            ArrivalStatus::Draft
        };
        self.db(move |s| s.mark_arrival(arrival_id, status, None))
            .await?;
        let message = if sent {
            "Invio incerto confermato dall'utente"
        } else {
            "Invio incerto riportato a bozza dall'utente"
        };
        self.log(EventLevel::Info, "submit", account_id, message.into())
            .await;
        Ok(())
    }

    /// Crea una bozza con le sole schedine scartate di un invio parziale.
    ///
    /// L'arrivo originale resta invariato, con la sua data di invio. Ripetere la
    /// chiamata restituisce la stessa bozza finché esiste. Un componente scartato
    /// senza il suo capo va corretto dall'utente (per esempio in ospite singolo).
    pub async fn draft_from_rejected(&self, arrival_id: i64) -> Result<i64> {
        let account_id = self.load_arrival(arrival_id).await?.account_id;
        let state = self.account_state(account_id);
        let _guard = state.arrivals.lock().await;
        let mut arrival = self.load_arrival(arrival_id).await?;
        ensure_same_account(&arrival, account_id)?;
        if arrival.status != ArrivalStatus::PartiallySent {
            return Err(AppError::Invalid(
                "Solo un arrivo inviato in parte ha schedine da reinviare".into(),
            ));
        }
        let guests = stored_guests(&arrival)?;
        let mut report: SubmitReport = arrival
            .outcome_json
            .as_deref()
            .and_then(|json| serde_json::from_str(json).ok())
            .ok_or_else(|| AppError::Invalid("Esito dell'invio non leggibile".into()))?;
        if let Some(existing) = report.resubmission
            && self.db(move |s| s.arrival(existing)).await?.is_some()
        {
            return Ok(existing);
        }
        let rejected: Vec<_> = report
            .rows
            .iter()
            .filter(|r| !r.ok)
            .filter_map(|r| guests.get(r.index))
            .collect();
        let draft = Arrival {
            id: None,
            account_id,
            apartment_id: arrival.apartment_id,
            guests_json: to_json(&rejected)?,
            arrival_date: arrival.arrival_date,
            status: ArrivalStatus::Draft,
            created_at: Timestamp::now(),
            sent_at: None,
            outcome_json: None,
        };
        self.blocking(move |app| {
            let store = &app.inner.store;
            let id = store.save_arrival(&draft)?;
            report.resubmission = Some(id);
            // Non `mark_arrival`: sposterebbe la data di invio.
            arrival.outcome_json = Some(to_json(&report)?);
            if let Err(error) = store.save_arrival(&arrival) {
                store.delete_arrival(id)?;
                return Err(error.into());
            }
            Ok(id)
        })
        .await
    }

    async fn record(&self, report: &SubmitReport) -> Result<()> {
        let (id, status, json) = (report.arrival_id, report.status, to_json(report)?);
        self.db(move |s| s.mark_arrival(id, status, Some(&json)))
            .await
    }

    async fn revert(&self, arrival: &Arrival) -> Result<()> {
        let arrival = arrival.clone();
        self.db(move |s| s.save_arrival(&arrival)).await.map(drop)
    }

    /// Nel registro finiscono solo conteggi: i dettagli possono citare i dati.
    async fn log_submission(&self, account_id: i64, report: &SubmitReport) {
        let total = report.rows.len();
        let accepted = report.rows.iter().filter(|r| r.ok).count();
        let (level, text) = match (report.stage, report.status) {
            (SubmitStage::Test, _) if report.all_accepted => (
                EventLevel::Info,
                format!("Verifica superata: {total} schedine"),
            ),
            (SubmitStage::Test, _) => (
                EventLevel::Warning,
                format!(
                    "Verifica: {} schedine scartate su {total}",
                    total - accepted
                ),
            ),
            (SubmitStage::Send, ArrivalStatus::Sent) => {
                (EventLevel::Info, format!("Inviate {total} schedine"))
            }
            (SubmitStage::Send, ArrivalStatus::PartiallySent) => (
                EventLevel::Warning,
                format!("Acquisite {accepted} schedine su {total}"),
            ),
            (SubmitStage::Send, ArrivalStatus::Uncertain) => {
                (EventLevel::Error, "Esito dell'invio incerto".to_owned())
            }
            (SubmitStage::Send, _) => (EventLevel::Error, "Invio rifiutato".to_owned()),
        };
        self.log(level, "submit", account_id, text).await;
    }
}

impl SubmitReport {
    fn set_rows(&mut self, outcome: BatchOutcome) {
        self.all_accepted = outcome.rows.iter().all(|r| r.ok);
        self.rows = outcome
            .rows
            .into_iter()
            .enumerate()
            .map(|(index, row)| RowReport {
                index,
                ok: row.ok,
                message: row.error.as_ref().map(ToString::to_string),
                error: row.error,
            })
            .collect();
    }
}

/// Il conteggio dichiarato deve coincidere con gli esiti per riga: in caso
/// contrario non si sa cosa sia stato accettato.
fn ensure_consistent(outcome: &BatchOutcome) -> std::result::Result<(), ApiError> {
    let accepted = outcome.rows.iter().filter(|r| r.ok).count();
    if usize::try_from(outcome.valid_count).is_ok_and(|n| n == accepted) {
        Ok(())
    } else {
        Err(ApiError::Malformed(format!(
            "{} schedine valide dichiarate, {accepted} nel dettaglio",
            outcome.valid_count
        )))
    }
}

/// Vero se il codice indica un rifiuto prima dell'acquisizione. Gli errori
/// generici o di salvataggio (13, 14, 99, sconosciuti) possono invece arrivare
/// dopo che una parte delle schedine è stata acquisita.
fn is_refusal(error: &ServiceError) -> bool {
    matches!(error.code, Some(1..=12 | 40 | 60))
}

fn apartment_for(account: &Account, arrival: &Arrival) -> Result<Option<i32>> {
    match account.kind {
        AccountKind::Single => Ok(None),
        AccountKind::Apartments => arrival
            .apartment_id
            .or(account.default_apartment)
            .map(Some)
            .ok_or_else(|| AppError::Invalid("Scegli l'appartamento dell'arrivo".into())),
    }
}
