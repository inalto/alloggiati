//! Persistenza locale: SQLite, archivio dei PDF delle ricevute e segreti nel
//! portachiavi di sistema.
//!
//! Gli ospiti sono JSON opaco: questo crate non conosce il dominio.
#![forbid(unsafe_code)]

mod error;
mod files;
mod migrations;
pub mod secrets;
mod sql;
mod store;
mod types;

pub use error::{Result, StoreError};
pub use files::{receipt_path, write_atomic};
pub use store::Store;
pub use types::{
    Account, AccountKind, Arrival, ArrivalFilter, ArrivalStatus, Event, EventLevel, ReceiptRow,
    ReceiptState, Settings,
};
