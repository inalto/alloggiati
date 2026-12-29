//! Errore unico dei casi d'uso, serializzabile verso l'interfaccia.

use std::path::PathBuf;

use alloggiati_api::{ApiError, ErrorKind, ServiceError};
use alloggiati_domain::RecordError;
use alloggiati_store::{ArrivalStatus, StoreError, secrets::SecretError};
use serde::{Serialize, Serializer, ser::SerializeStruct};

use crate::guests::GuestIssue;

/// Risultato dei casi d'uso.
pub type Result<T> = std::result::Result<T, AppError>;

/// Errore di un caso d'uso. In JSON: `{"kind", "message", "issues"}`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AppError {
    /// Codici 1-7: utente, password o WSKEY da correggere.
    #[error("Credenziali rifiutate dal servizio Alloggiati: {0}")]
    Credentials(ServiceError),
    #[error("Password e WSKEY non salvate per l'utente {username}: inseriscile nelle impostazioni")]
    MissingCredentials { username: String },
    /// Le credenziali erano già state rifiutate: si attende che vengano corrette.
    #[error(
        "Sincronizzazione sospesa: le credenziali sono state rifiutate, aggiornale nelle impostazioni"
    )]
    SyncPaused,
    /// Un altro processo sta già scaricando le ricevute.
    #[error("Sincronizzazione già in corso in un'altra finestra o processo")]
    SyncInProgress,
    #[error(transparent)]
    Api(ApiError),
    #[error("Archivio locale: {0}")]
    Store(#[from] StoreError),
    #[error("Portachiavi: {0}")]
    Secret(#[from] SecretError),
    #[error("Account {0} non trovato")]
    AccountNotFound(i64),
    #[error("Arrivo {0} non trovato")]
    ArrivalNotFound(i64),
    /// Nulla è stato inviato: i dati degli ospiti vanno corretti.
    #[error("Controlla i dati degli ospiti: {} da correggere", issues.len())]
    Validation { issues: Vec<GuestIssue> },
    #[error("{}", not_sendable(*.status))]
    NotSendable { status: ArrivalStatus },
    #[error("Schedina non componibile: {0}")]
    Record(#[from] RecordError),
    #[error("{0}")]
    Invalid(String),
    #[error("Impossibile scrivere in {}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("Errore nel calcolo di una data: {0}")]
    Time(#[from] jiff::Error),
    #[error("Operazione interrotta")]
    Interrupted,
}

fn not_sendable(status: ArrivalStatus) -> &'static str {
    match status {
        ArrivalStatus::Uncertain => {
            "Esito dell'invio incerto: controlla \"Analisi Invii\" sul portale prima di inviare di nuovo"
        }
        ArrivalStatus::PartiallySent => {
            "Arrivo già inviato in parte: crea un nuovo arrivo con le sole schedine scartate"
        }
        _ => "Arrivo già inviato",
    }
}

impl From<ApiError> for AppError {
    fn from(error: ApiError) -> Self {
        match error {
            ApiError::Service(e) if e.kind() == ErrorKind::Credentials => Self::Credentials(e),
            other => Self::Api(other),
        }
    }
}

impl AppError {
    /// Categoria stabile, per il codice dell'interfaccia.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Credentials(_) => "credentials",
            Self::MissingCredentials { .. } => "missingCredentials",
            Self::SyncPaused => "syncPaused",
            Self::SyncInProgress => "syncInProgress",
            Self::Api(ApiError::Network(_) | ApiError::Timeout) => "network",
            Self::Api(ApiError::Service(e)) if e.kind() == ErrorKind::Maintenance => "maintenance",
            Self::Api(_) => "service",
            Self::Store(_) => "store",
            Self::Secret(_) => "secret",
            Self::AccountNotFound(_) | Self::ArrivalNotFound(_) => "notFound",
            Self::Validation { .. } => "validation",
            Self::NotSendable { .. } => "notSendable",
            Self::Record(_) | Self::Invalid(_) => "invalid",
            Self::Io { .. } => "io",
            Self::Time(_) | Self::Interrupted => "internal",
        }
    }

    /// Vero se l'utente deve correggere le credenziali: non ritentare in automatico.
    #[must_use]
    pub fn needs_credentials(&self) -> bool {
        matches!(
            self,
            Self::Credentials(_) | Self::MissingCredentials { .. } | Self::SyncPaused
        )
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let issues: &[GuestIssue] = match self {
            Self::Validation { issues } => issues,
            _ => &[],
        };
        let mut out = serializer.serialize_struct("AppError", 3)?;
        out.serialize_field("kind", self.kind())?;
        out.serialize_field("message", &self.to_string())?;
        out.serialize_field("issues", issues)?;
        out.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_are_told_apart_and_serialized() {
        let service = |code| {
            ApiError::Service(ServiceError {
                code: Some(code),
                description: "DES".into(),
                detail: String::new(),
            })
        };
        for code in 1..=7 {
            assert!(AppError::from(service(code)).needs_credentials());
        }
        for (error, kind) in [
            (service(9), "service"),
            (service(60), "maintenance"),
            (ApiError::Timeout, "network"),
        ] {
            let error = AppError::from(error);
            assert!(!error.needs_credentials());
            assert_eq!(error.kind(), kind);
        }
        let json = serde_json::to_value(AppError::from(service(4))).unwrap();
        assert_eq!(json["kind"], "credentials");
        assert!(json["message"].as_str().unwrap().contains("codice 4"));
        assert_eq!(json["issues"], serde_json::json!([]));
    }
}
