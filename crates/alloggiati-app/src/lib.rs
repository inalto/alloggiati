//! Casi d'uso dell'app: sessione, invio delle schedine, ricevute, promemoria.
//!
//! Nessuna dipendenza dall'interfaccia: la usano sia Tauri sia la riga di comando.

#![forbid(unsafe_code)]

mod accounts;
mod apartments;
mod app;
mod clock;
mod error;
mod guests;
mod notify;
mod reminders;
mod scan_map;
mod session;
mod submit;
mod sync;

pub use apartments::Apartment;
pub use app::App;
pub use clock::{TIME_ZONE, today_in_rome};
pub use error::{AppError, Result};
pub use guests::{ArrivalDraft, DocumentInput, GuestInput, GuestIssue, check_guests};
pub use notify::{
    MultiNotifier, Notification, NotificationKind, Notifier, NotifyError, NtfyNotifier,
    NullNotifier,
};
pub use reminders::{Reminder, ReminderKind};
pub use scan_map::GuestDraft;
pub use session::{LoginInfo, Session};
pub use submit::{RowReport, SubmitMode, SubmitReport, SubmitStage};
pub use sync::{DayOutcome, SyncDay, SyncReport, SyncStatus};
