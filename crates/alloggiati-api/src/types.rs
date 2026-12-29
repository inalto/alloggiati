use std::fmt;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::ServiceError;

/// Token di sessione rilasciato da `GenerateToken`.
#[derive(Clone, PartialEq, Eq)]
pub struct Token {
    pub token: String,
    pub issued: Timestamp,
    pub expires: Timestamp,
}

impl fmt::Debug for Token {
    /// Il valore del token non compare mai nei log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Token")
            .field("token", &"[nascosto]")
            .field("issued", &self.issued)
            .field("expires", &self.expires)
            .finish()
    }
}

/// Esito di `Test` o `Send`, con una riga per ogni schedina nello stesso ordine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchOutcome {
    /// `SchedineValide` dichiarato dal servizio.
    pub valid_count: u32,
    pub rows: Vec<RowOutcome>,
}

/// Esito di una singola schedina.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowOutcome {
    pub ok: bool,
    /// Presente se e solo se `ok` è falso.
    pub error: Option<ServiceError>,
}

/// Tabelle scaricabili con l'operazione `Tabella` (CSV con separatore `;`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TableKind {
    /// `Luoghi`: comuni e stati insieme.
    Places,
    /// `Tipi_Documento`
    DocumentTypes,
    /// `Tipi_Alloggiato`
    GuestTypes,
    /// `TipoErrore`
    ErrorTypes,
    /// `ListaAppartamenti`: solo per utenze "Gestione Appartamenti".
    Apartments,
}

impl TableKind {
    /// Nome usato nel WSDL (`TipoTabella`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Places => "Luoghi",
            Self::DocumentTypes => "Tipi_Documento",
            Self::GuestTypes => "Tipi_Alloggiato",
            Self::ErrorTypes => "TipoErrore",
            Self::Apartments => "ListaAppartamenti",
        }
    }
}

/// Dati per `GestioneAppartamenti_AggiungiAppartamento`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewApartment {
    pub description: String,
    /// Codice a 9 cifre del comune, nella provincia di competenza dell'utente.
    pub comune_code: String,
    pub address: String,
    pub owner: String,
}
