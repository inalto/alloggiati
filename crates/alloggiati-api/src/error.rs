use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errore applicativo restituito dal servizio (`esito=false`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceError {
    /// `ErroreCod`; `None` se assente o non numerico.
    pub code: Option<u16>,
    /// `ErroreDes`, per esempio `SCHEDINA_CAMPO_NON_CORRETTO`.
    pub description: String,
    /// `ErroreDettaglio`, testo libero.
    pub detail: String,
}

/// Classificazione dei codici della tabella `TipoErrore`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    /// Codici 1-7: utente, password o WSKEY. Mai ritentare in automatico.
    Credentials,
    /// Codice 9: token non valido, va rigenerato (una sola volta).
    TokenInvalid,
    /// Codici 11-14: errore sulla singola schedina.
    Row,
    /// Codice 60: servizio in manutenzione.
    Maintenance,
    /// Codice 51: ricevuta non recuperabile, anche per giorni senza invii.
    Receipt,
    /// Ogni altro codice, compresi quelli sconosciuti.
    Other,
}

impl ServiceError {
    /// Categoria dell'errore, decisa solo in base al codice.
    pub fn kind(&self) -> ErrorKind {
        match self.code {
            Some(1..=7) => ErrorKind::Credentials,
            Some(9) => ErrorKind::TokenInvalid,
            Some(11..=14) => ErrorKind::Row,
            Some(51) => ErrorKind::Receipt,
            Some(60) => ErrorKind::Maintenance,
            _ => ErrorKind::Other,
        }
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let description = match self.description.trim() {
            "" => "errore senza descrizione",
            text => text,
        };
        f.write_str(description)?;
        let detail = self.detail.trim();
        if !detail.is_empty() {
            write!(f, ": {detail}")?;
        }
        if let Some(code) = self.code {
            write!(f, " (codice {code})")?;
        }
        Ok(())
    }
}

impl std::error::Error for ServiceError {}

/// Errore di una chiamata al web service.
///
/// Su [`Client::send`](crate::Client::send): [`ApiError::InvalidRequest`] significa
/// che nulla è partito, [`ApiError::Service`] che il servizio ha rifiutato
/// l'operazione. Ogni altra variante, non solo [`ApiError::Timeout`], lascia
/// l'esito incerto: l'invio non va ripetuto in automatico.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ApiError {
    /// `esito=false` a livello di operazione.
    #[error("Il servizio Alloggiati ha rifiutato la richiesta: {0}")]
    Service(ServiceError),
    /// Connessione non riuscita o interrotta.
    #[error("Errore di rete: {0}")]
    Network(String),
    /// Nessuna risposta completa entro il tempo massimo.
    #[error("Il servizio Alloggiati non ha risposto in tempo")]
    Timeout,
    /// Stato HTTP inatteso, senza SOAP Fault.
    #[error("Il servizio Alloggiati ha risposto con lo stato HTTP {0}")]
    Http(u16),
    /// SOAP Fault, con il testo di `faultstring`.
    #[error("Errore interno del servizio Alloggiati: {0}")]
    Fault(String),
    /// Risposta ricevuta ma non conforme al WSDL.
    #[error("Risposta del servizio Alloggiati non valida: {0}")]
    Malformed(String),
    /// Richiesta scartata in locale: non è stato inviato nulla.
    #[error("Richiesta non valida: {0}")]
    InvalidRequest(String),
    /// `Ricevuta` con esito positivo ma PDF assente o vuoto.
    #[error("Nessuna ricevuta disponibile per la data richiesta")]
    EmptyReceipt,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(code: Option<u16>) -> ServiceError {
        ServiceError {
            code,
            description: "DES".into(),
            detail: String::new(),
        }
    }

    #[test]
    fn classifies_every_official_code() {
        let expected = [
            (1..=7, ErrorKind::Credentials),
            (8..=8, ErrorKind::Other),
            (9..=9, ErrorKind::TokenInvalid),
            (10..=10, ErrorKind::Other),
            (11..=14, ErrorKind::Row),
            (40..=41, ErrorKind::Other),
            (50..=50, ErrorKind::Other),
            (51..=51, ErrorKind::Receipt),
            (60..=60, ErrorKind::Maintenance),
            (99..=99, ErrorKind::Other),
        ];
        for (codes, kind) in expected {
            for code in codes {
                assert_eq!(error(Some(code)).kind(), kind, "codice {code}");
            }
        }
        assert_eq!(error(None).kind(), ErrorKind::Other);
    }

    #[test]
    fn display_omits_missing_parts() {
        assert_eq!(error(Some(1)).to_string(), "DES (codice 1)");
        let full = ServiceError {
            detail: "Data di Arrivo Errata".into(),
            ..error(Some(12))
        };
        assert_eq!(full.to_string(), "DES: Data di Arrivo Errata (codice 12)");
        let empty = ServiceError {
            description: String::new(),
            ..error(None)
        };
        assert_eq!(empty.to_string(), "errore senza descrizione");
    }
}
