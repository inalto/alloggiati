//! Conversioni tra i tipi del crate e le colonne SQLite.

use jiff::{Timestamp, civil::Date};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};

use crate::types::{AccountKind, ArrivalStatus, EventLevel, ReceiptState};

/// Data civile salvata come `aaaa-mm-gg`.
pub(crate) struct SqlDate(pub Date);

impl ToSql for SqlDate {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.0.to_string().into())
    }
}

impl FromSql for SqlDate {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value
            .as_str()?
            .parse()
            .map(Self)
            .map_err(|e: jiff::Error| FromSqlError::Other(Box::new(e)))
    }
}

/// Istante salvato come nanosecondi Unix.
pub(crate) struct SqlTimestamp(pub Timestamp);

impl ToSql for SqlTimestamp {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        i64::try_from(self.0.as_nanosecond())
            .map(Into::into)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
    }
}

impl FromSql for SqlTimestamp {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Timestamp::from_nanosecond(i128::from(value.as_i64()?))
            .map(Self)
            .map_err(|e| FromSqlError::Other(Box::new(e)))
    }
}

macro_rules! sql_text_enum {
    ($ty:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl ToSql for $ty {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(match self { $(Self::$variant => $text),+ }.into())
            }
        }
        impl FromSql for $ty {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                match value.as_str()? {
                    $($text => Ok(Self::$variant),)+
                    other => Err(FromSqlError::Other(
                        format!("valore sconosciuto per {}: {other}", stringify!($ty)).into(),
                    )),
                }
            }
        }
    };
}

sql_text_enum!(AccountKind { Single => "single", Apartments => "apartments" });
sql_text_enum!(ArrivalStatus {
    Draft => "draft",
    Sent => "sent",
    PartiallySent => "partially_sent",
    Uncertain => "uncertain",
    Failed => "failed",
});
sql_text_enum!(ReceiptState {
    Downloaded => "downloaded",
    NoSubmissions => "no_submissions",
    Error => "error",
});
sql_text_enum!(EventLevel { Info => "info", Warning => "warning", Error => "error" });
