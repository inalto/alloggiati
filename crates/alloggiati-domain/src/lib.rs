//! Dominio di Alloggiati Web: schedine, tracciato record da 168 caratteri,
//! validazione, traslitterazione e tabelle ufficiali. Nessun I/O.
#![forbid(unsafe_code)]

mod guest;
mod record;
mod tables;
mod text;
mod validate;

pub use guest::{Document, Guest, GuestField, GuestType, InvalidPlaceCode, PlaceCode, Sex};
pub use record::{RECORD_LEN, RecordError, build_records, parse_record};
pub use tables::{DocType, Place, PlaceKind, TableError, Tables};
pub use text::transliterate;
pub use validate::{GroupError, ValidationError, validate_group};

/// Codice Alloggiati dell'Italia (stato di nascita e cittadinanza).
pub const ITALY: &str = "100000100";
