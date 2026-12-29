//! Errori dell'archivio locale.

use std::path::PathBuf;

/// Risultato delle operazioni sull'archivio.
pub type Result<T> = std::result::Result<T, StoreError>;

/// Errore dell'archivio locale. I messaggi non contengono mai dati degli ospiti.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    #[error("impossibile accedere a {}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("errore del database locale: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("impossibile aggiornare la struttura del database locale: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("errore nel calcolo di una data: {0}")]
    Time(#[from] jiff::Error),
    #[error("dato non valido: {0}")]
    Invalid(String),
    #[error("{what} {id} non trovato")]
    NotFound { what: &'static str, id: i64 },
    #[error("esiste già un account con il nome utente «{0}»")]
    DuplicateUsername(String),
}
