//! Tipi salvati nell'archivio locale.

use std::{fmt, path::PathBuf};

use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Tipo di utenza sul portale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountKind {
    /// Singola struttura.
    #[default]
    Single,
    /// Gestione appartamenti.
    Apartments,
}

/// Utenza Alloggiati Web, senza segreti (quelli stanno in [`crate::secrets`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// `0` per un account non ancora salvato.
    #[serde(default)]
    pub id: i64,
    pub label: String,
    pub username: String,
    pub kind: AccountKind,
    pub default_apartment: Option<i32>,
}

/// Stato di un arrivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArrivalStatus {
    #[default]
    Draft,
    Sent,
    PartiallySent,
    /// Esito dell'invio sconosciuto (es. timeout): mai reinviare in automatico.
    Uncertain,
    Failed,
}

/// Arrivo con i suoi ospiti (JSON opaco).
///
/// `Debug` non mostra ospiti ed esito, per non far finire dati personali nei log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Arrival {
    pub id: Option<i64>,
    pub account_id: i64,
    pub apartment_id: Option<i32>,
    pub guests_json: String,
    pub arrival_date: Date,
    pub status: ArrivalStatus,
    pub created_at: Timestamp,
    pub sent_at: Option<Timestamp>,
    pub outcome_json: Option<String>,
}

impl Arrival {
    /// Vero se i dati degli ospiti sono stati cancellati da
    /// [`Store::purge_guest_data`](crate::Store::purge_guest_data) o
    /// [`Store::purge_unsent_guests`](crate::Store::purge_unsent_guests).
    #[must_use]
    pub fn is_anonymized(&self) -> bool {
        is_anonymized(&self.guests_json)
    }

    /// Numero di ospiti; resta disponibile anche dopo l'anonimizzazione.
    #[must_use]
    pub fn guest_count(&self) -> usize {
        guest_count(&self.guests_json)
    }
}

impl fmt::Debug for Arrival {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Arrival")
            .field("id", &self.id)
            .field("account_id", &self.account_id)
            .field("apartment_id", &self.apartment_id)
            .field("guests", &self.guest_count())
            .field("arrival_date", &self.arrival_date)
            .field("status", &self.status)
            .field("created_at", &self.created_at)
            .field("sent_at", &self.sent_at)
            .finish_non_exhaustive()
    }
}

const ANONYMIZED_KEY: &str = "anonymized";

fn guest_count(guests_json: &str) -> usize {
    match serde_json::from_str(guests_json) {
        Ok(Value::Array(guests)) => guests.len(),
        Ok(Value::Object(_)) => 1,
        _ => 0,
    }
}

/// Un segnaposto `{"anonymized":true}` per ospite: conserva solo il numero.
pub(crate) fn anonymize(guests_json: &str) -> String {
    Value::Array(vec![
        json!({ ANONYMIZED_KEY: true });
        guest_count(guests_json)
    ])
    .to_string()
}

pub(crate) fn is_anonymized(guests_json: &str) -> bool {
    match serde_json::from_str(guests_json) {
        Ok(Value::Array(guests)) => {
            !guests.is_empty()
                && guests
                    .iter()
                    .all(|g| g[ANONYMIZED_KEY] == Value::Bool(true))
        }
        _ => false,
    }
}

/// Criteri di ricerca degli arrivi; i campi vuoti non filtrano.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArrivalFilter {
    pub account_id: Option<i64>,
    /// Vuoto = tutti gli stati.
    pub statuses: Vec<ArrivalStatus>,
    /// Data di arrivo minima, inclusa.
    pub arrival_from: Option<Date>,
    /// Data di arrivo massima, inclusa.
    pub arrival_to: Option<Date>,
    /// Giorno di invio (fuso Europe/Rome), cioè la data della ricevuta.
    pub sent_on: Option<Date>,
    pub limit: Option<u32>,
}

/// Stato della ricevuta di un giorno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReceiptState {
    Downloaded,
    NoSubmissions,
    Error,
}

/// Ricevuta di un giorno.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptRow {
    pub account_id: i64,
    pub date: Date,
    pub state: ReceiptState,
    pub path: Option<PathBuf>,
    pub updated_at: Timestamp,
}

/// Gravità di un evento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EventLevel {
    #[default]
    Info,
    Warning,
    Error,
}

/// Voce del registro attività. `message` non deve contenere dati degli ospiti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// Assegnato dall'archivio; ignorato in scrittura.
    pub id: Option<i64>,
    pub at: Timestamp,
    pub account_id: Option<i64>,
    pub level: EventLevel,
    /// Categoria leggibile dal codice, es. `"sync"`.
    pub kind: String,
    pub message: String,
}

impl Event {
    /// Nuovo evento con l'ora corrente.
    #[must_use]
    pub fn new(
        level: EventLevel,
        kind: impl Into<String>,
        account_id: Option<i64>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            id: None,
            at: Timestamp::now(),
            account_id,
            level,
            kind: kind.into(),
            message: message.into(),
        }
    }
}

/// Impostazioni dell'app. I campi mancanti nel JSON salvato prendono il valore predefinito.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub receipts_dir: Option<PathBuf>,
    pub auto_sync: bool,
    /// Ora locale della sincronizzazione, 0..=23.
    pub sync_hour: u8,
    pub notify_receipts: bool,
    pub notify_reminders: bool,
    pub ntfy_topic: Option<String>,
    pub ntfy_server: String,
    pub ocr_enabled: bool,
    pub ollama_enabled: bool,
    pub ollama_url: String,
    pub ollama_model: String,
    /// Cancella i dati degli ospiti dopo il download della ricevuta, e quelli degli
    /// arrivi mai inviati quando non si possono più inviare.
    pub purge_after_receipt: bool,
    /// Cerca una volta al giorno se c'è una versione nuova. Solo l'app per computer.
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            receipts_dir: None,
            auto_sync: true,
            sync_hour: 9,
            notify_receipts: true,
            notify_reminders: true,
            ntfy_topic: None,
            ntfy_server: "https://ntfy.sh".into(),
            ocr_enabled: true,
            ollama_enabled: false,
            ollama_url: "http://localhost:11434".into(),
            ollama_model: "qwen3.5:2b".into(),
            purge_after_receipt: true,
            check_updates: true,
        }
    }
}
