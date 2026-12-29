//! Schema SQL e sue evoluzioni. Le migrazioni pubblicate non si modificano: se ne aggiungono di nuove.

use rusqlite_migration::{M, Migrations};

// Date: testo ISO `aaaa-mm-gg`. Istanti: nanosecondi Unix (ordinabili senza ambiguità).
const V1: &str = "
CREATE TABLE accounts (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    label             TEXT NOT NULL,
    username          TEXT NOT NULL UNIQUE COLLATE NOCASE,
    kind              TEXT NOT NULL,
    default_apartment INTEGER
) STRICT;

CREATE TABLE key_values (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

CREATE TABLE arrivals (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id   INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    apartment_id INTEGER,
    guests_json  TEXT NOT NULL,
    arrival_date TEXT NOT NULL,
    status       TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    sent_at      INTEGER,
    outcome_json TEXT,
    anonymized   INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX arrivals_by_account_date ON arrivals(account_id, arrival_date);
CREATE INDEX arrivals_by_status_sent ON arrivals(status, sent_at);

CREATE TABLE receipts (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    date       TEXT NOT NULL,
    state      TEXT NOT NULL,
    path       TEXT,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, date)
) STRICT, WITHOUT ROWID;

CREATE TABLE events (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    at         INTEGER NOT NULL,
    account_id INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
    level      TEXT NOT NULL,
    kind       TEXT NOT NULL,
    message    TEXT NOT NULL
) STRICT;
CREATE INDEX events_by_kind ON events(kind, id);
";

// Ultima modifica: 0 per gli arrivi precedenti, per cui vale la data di arrivo.
const V2: &str = "ALTER TABLE arrivals ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;";

pub(crate) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(V1), M::up(V2)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        migrations().validate().unwrap();
    }
}
