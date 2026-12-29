//! Date nel fuso italiano, che è quello del portale.

use jiff::{Timestamp, civil::Date};

/// Fuso orario del servizio.
pub const TIME_ZONE: &str = "Europe/Rome";

/// Data odierna in Italia, qualunque sia il fuso del dispositivo.
pub fn today_in_rome() -> std::result::Result<Date, jiff::Error> {
    rome_date(Timestamp::now())
}

/// Giorno italiano di un istante.
pub(crate) fn rome_date(at: Timestamp) -> std::result::Result<Date, jiff::Error> {
    Ok(at.in_tz(TIME_ZONE)?.date())
}

/// Data nel formato `gg/mm/aaaa`.
pub(crate) fn italian(date: Date) -> String {
    format!("{:02}/{:02}/{}", date.day(), date.month(), date.year())
}
