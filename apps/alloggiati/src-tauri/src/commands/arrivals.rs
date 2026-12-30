//! Arrivi: bozze, controllo, invio.

use alloggiati_app::{
    AppError, ArrivalDraft, GuestInput, GuestIssue, SubmitMode, SubmitReport, today_in_rome,
};
use alloggiati_store::{Arrival, ArrivalFilter, ArrivalStatus, Store};
use jiff::{Timestamp, civil::Date};
use serde::Serialize;
use tauri::State;

use crate::{
    backend::{Backend, blocking},
    error::{UiError, UiResult},
};

/// Riga dell'elenco degli arrivi.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrivalSummary {
    id: i64,
    account_id: i64,
    apartment_id: Option<i32>,
    arrival_date: Date,
    status: ArrivalStatus,
    created_at: Timestamp,
    sent_at: Option<Timestamp>,
    guest_count: usize,
    /// Cognome e nome del primo ospite, se scritti e non ancora cancellati.
    first_guest: Option<String>,
    /// I dati degli ospiti sono stati cancellati.
    anonymized: bool,
    /// Non resta nulla da fare: inviato, scartate reinviate o dati già cancellati.
    settled: bool,
}

/// Arrivo completo.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrivalDetail {
    #[serde(flatten)]
    summary: ArrivalSummary,
    /// Vuoto se i dati sono stati cancellati.
    guests: Vec<GuestInput>,
    /// Esito dell'ultima verifica o dell'invio.
    report: Option<SubmitReport>,
}

fn detail(store: &Store, arrival: &Arrival) -> UiResult<ArrivalDetail> {
    let anonymized = arrival.is_anonymized();
    let guests: Vec<GuestInput> = if anonymized {
        Vec::new()
    } else {
        // L'errore di serde può citare il contenuto: non va propagato.
        serde_json::from_str(&arrival.guests_json)
            .map_err(|_| UiError::invalid("I dati salvati degli ospiti non sono leggibili"))?
    };
    Ok(ArrivalDetail {
        summary: summary(store, arrival, guests.first())?,
        guests,
        report: report(arrival),
    })
}

fn report(arrival: &Arrival) -> Option<SubmitReport> {
    serde_json::from_str(arrival.outcome_json.as_deref()?).ok()
}

fn is_settled(store: &Store, arrival: &Arrival) -> UiResult<bool> {
    Ok(match arrival.status {
        ArrivalStatus::Sent => true,
        ArrivalStatus::Uncertain => false,
        _ if arrival.is_anonymized() => true,
        ArrivalStatus::Draft | ArrivalStatus::Failed => false,
        ArrivalStatus::PartiallySent => {
            let Some(id) = report(arrival).and_then(|r| r.resubmission) else {
                return Ok(false);
            };
            // Se il nuovo invio è incerto o parziale è lui a restare in sospeso.
            store
                .arrival(id)?
                .is_some_and(|a| !matches!(a.status, ArrivalStatus::Draft | ArrivalStatus::Failed))
        }
    })
}

fn summary(
    store: &Store,
    arrival: &Arrival,
    first: Option<&GuestInput>,
) -> UiResult<ArrivalSummary> {
    Ok(ArrivalSummary {
        id: arrival.id.unwrap_or_default(),
        account_id: arrival.account_id,
        apartment_id: arrival.apartment_id,
        arrival_date: arrival.arrival_date,
        status: arrival.status,
        created_at: arrival.created_at,
        sent_at: arrival.sent_at,
        guest_count: arrival.guest_count(),
        first_guest: first
            .map(|g| {
                format!("{} {}", g.surname.trim(), g.name.trim())
                    .trim()
                    .to_owned()
            })
            .filter(|name| !name.is_empty()),
        anonymized: arrival.is_anonymized(),
        settled: is_settled(store, arrival)?,
    })
}

/// Salva una bozza anche incompleta (`id` assente ne crea una) e ne restituisce l'id.
#[tauri::command]
pub async fn save_draft(backend: State<'_, Backend>, draft: ArrivalDraft) -> UiResult<i64> {
    Ok(backend.app()?.save_draft(draft).await?)
}

#[tauri::command]
pub async fn get_arrival(backend: State<'_, Backend>, arrival_id: i64) -> UiResult<ArrivalDetail> {
    backend
        .blocking(move |app| {
            let arrival = app
                .store()
                .arrival(arrival_id)?
                .ok_or(AppError::ArrivalNotFound(arrival_id))?;
            detail(app.store(), &arrival)
        })
        .await
}

/// Con `open` restano solo gli arrivi su cui c'è ancora qualcosa da fare.
#[tauri::command]
pub async fn list_arrivals(
    backend: State<'_, Backend>,
    filter: Option<ArrivalFilter>,
    open: Option<bool>,
) -> UiResult<Vec<ArrivalSummary>> {
    backend
        .blocking(move |app| {
            let mut filter = filter.unwrap_or_default();
            let open = open.unwrap_or_default();
            let mut limit = usize::MAX;
            if open {
                if filter.statuses.is_empty() {
                    filter.statuses = vec![
                        ArrivalStatus::Draft,
                        ArrivalStatus::Failed,
                        ArrivalStatus::Uncertain,
                        ArrivalStatus::PartiallySent,
                    ];
                }
                // Il limite vale su ciò che resta dopo la selezione.
                limit = filter
                    .limit
                    .take()
                    .map_or(limit, |n| usize::try_from(n).unwrap_or(limit));
            }
            let store = app.store();
            let mut found = Vec::new();
            for arrival in store.arrivals(&filter)? {
                if found.len() >= limit {
                    break;
                }
                // Un arrivo illeggibile resta nell'elenco, così si può eliminare.
                let guests: Vec<GuestInput> = if arrival.is_anonymized() {
                    Vec::new()
                } else {
                    serde_json::from_str(&arrival.guests_json).unwrap_or_default()
                };
                let summary = summary(store, &arrival, guests.first())?;
                if !(open && summary.settled) {
                    found.push(summary);
                }
            }
            Ok(found)
        })
        .await
}

#[tauri::command]
pub async fn delete_arrival(backend: State<'_, Backend>, arrival_id: i64) -> UiResult<bool> {
    Ok(backend.app()?.delete_arrival(arrival_id).await?)
}

/// Controllo locale, senza rete e senza salvare: elenco vuoto se è tutto a posto.
#[tauri::command]
pub async fn check_guests(
    arrival_date: Date,
    guests: Vec<GuestInput>,
) -> UiResult<Vec<GuestIssue>> {
    blocking(move || {
        let today = today_in_rome().map_err(AppError::from)?;
        Ok(alloggiati_app::check_guests(&guests, arrival_date, today)
            .err()
            .unwrap_or_default())
    })
    .await
}

/// Verifica o invia un arrivo già salvato. Non viene mai ripetuto in automatico.
#[tauri::command]
pub async fn submit_arrival(
    backend: State<'_, Backend>,
    arrival_id: i64,
    mode: SubmitMode,
) -> UiResult<SubmitReport> {
    // Nulla parte se l'app sta per chiudersi per installare un aggiornamento.
    let Ok(_submitting) = backend.submissions.try_read() else {
        return Err(UiError::new(
            "busy",
            "L'app si sta aggiornando: invia dopo il riavvio",
        ));
    };
    Ok(backend.app()?.submit_arrival(arrival_id, mode).await?)
}

#[tauri::command]
pub async fn resolve_uncertain(
    backend: State<'_, Backend>,
    arrival_id: i64,
    sent: bool,
) -> UiResult<()> {
    Ok(backend.app()?.resolve_uncertain(arrival_id, sent).await?)
}

/// Bozza con le sole schedine scartate di un invio parziale.
#[tauri::command]
pub async fn draft_from_rejected(backend: State<'_, Backend>, arrival_id: i64) -> UiResult<i64> {
    Ok(backend.app()?.draft_from_rejected(arrival_id).await?)
}
