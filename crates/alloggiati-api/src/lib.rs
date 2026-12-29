//! Client SOAP 1.1 per il web service "Alloggiati Web" della Polizia di Stato.
//!
//! Le operazioni idempotenti vengono ritentate su errori di rete e risposte 5xx;
//! [`Client::send`], [`Client::add_apartment`] e [`Client::disable_apartment`]
//! partono una sola volta, perché il servizio non documenta alcuna
//! deduplicazione degli invii ripetuti.
#![forbid(unsafe_code)]

mod client;
mod envelope;
mod error;
mod response;
mod types;
mod xml;

pub use client::{Client, ClientConfig, DEFAULT_ENDPOINT, MAX_RECORDS};
pub use error::{ApiError, ErrorKind, ServiceError};
pub use types::{BatchOutcome, NewApartment, RowOutcome, TableKind, Token};
