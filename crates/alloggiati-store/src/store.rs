//! Archivio SQLite.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use jiff::{Timestamp, ToSpan, civil::Date};
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Params, Row, ToSql, TransactionBehavior,
    named_params, params, params_from_iter,
};
use serde::{Serialize, de::DeserializeOwned};

use crate::{
    error::{Result, StoreError},
    migrations::migrations,
    sql::{SqlDate, SqlTimestamp},
    types::{
        Account, Arrival, ArrivalFilter, ArrivalStatus, Event, ReceiptRow, ReceiptState, Settings,
        anonymize, is_anonymized,
    },
};

const DB_FILE: &str = "alloggiati.db";
const SETTINGS_KEY: &str = "settings";
const TIME_ZONE: &str = "Europe/Rome";
const BUSY_TIMEOUT: Duration = Duration::from_secs(10);
const BUSY_RETRY_DELAY: Duration = Duration::from_millis(20);
/// Eventi conservati nel registro; i più vecchi vengono eliminati.
const MAX_EVENTS: i64 = 5_000;

const ARRIVAL_COLUMNS: &str = "id, account_id, apartment_id, guests_json, arrival_date, status, \
                               created_at, sent_at, outcome_json";

/// Archivio locale. Condivisibile tra thread; le chiamate sono bloccanti ma brevi.
#[derive(Debug)]
pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    /// Apre (o crea) `data_dir/alloggiati.db` e applica le migrazioni.
    pub fn open(data_dir: &Path) -> Result<Self> {
        let io_error = |path: &Path| {
            let path = path.to_path_buf();
            move |source| StoreError::Io { path, source }
        };
        fs::create_dir_all(data_dir).map_err(io_error(data_dir))?;
        let path = data_dir.join(DB_FILE);
        restrict_permissions(&path).map_err(io_error(&path))?;
        Self::init(Connection::open(&path)?)
    }

    /// Archivio temporaneo in memoria.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.busy_timeout(BUSY_TIMEOUT)?;
        enable_wal(&conn)?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        // Azzera le pagine liberate: i dati cancellati non restano nel file.
        conn.pragma_update_and_check(None, "secure_delete", true, |_| Ok(()))?;
        migrate(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Un panic altrove non corrompe la connessione: le transazioni aperte fanno rollback.
    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // --- account ---------------------------------------------------------

    /// Tutti gli account, in ordine di creazione.
    pub fn accounts(&self) -> Result<Vec<Account>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, label, username, kind, default_apartment FROM accounts ORDER BY id",
        )?;
        let rows = stmt.query_map([], account_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Un account, se esiste.
    pub fn account(&self, id: i64) -> Result<Option<Account>> {
        Ok(self
            .lock()
            .query_row(
                "SELECT id, label, username, kind, default_apartment FROM accounts WHERE id = ?1",
                [id],
                account_from_row,
            )
            .optional()?)
    }

    /// Inserisce (`id == 0`) o aggiorna l'account e ne restituisce l'id.
    pub fn upsert_account(&self, account: &Account) -> Result<i64> {
        if account.username.trim().is_empty() {
            return Err(StoreError::Invalid("il nome utente è vuoto".into()));
        }
        let id = (account.id != 0).then_some(account.id);
        self.lock()
            .query_row(
                "INSERT INTO accounts (id, label, username, kind, default_apartment)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                    label = excluded.label, username = excluded.username,
                    kind = excluded.kind, default_apartment = excluded.default_apartment
                 RETURNING id",
                params![
                    id,
                    account.label,
                    account.username,
                    account.kind,
                    account.default_apartment
                ],
                |row| row.get(0),
            )
            .map_err(|e| match e.sqlite_error_code() {
                Some(ErrorCode::ConstraintViolation) => {
                    StoreError::DuplicateUsername(account.username.clone())
                }
                _ => e.into(),
            })
    }

    /// Elimina l'account con arrivi e stato ricevute; `false` se non esisteva.
    ///
    /// I PDF su disco (da conservare 5 anni) e i segreti non vengono toccati.
    pub fn delete_account(&self, id: i64) -> Result<bool> {
        let conn = self.lock();
        let deleted = conn.execute("DELETE FROM accounts WHERE id = ?1", [id])? > 0;
        if deleted {
            truncate_wal(&conn);
        }
        Ok(deleted)
    }

    // --- impostazioni e stato ----------------------------------------------

    /// Impostazioni salvate, o quelle predefinite.
    pub fn settings(&self) -> Result<Settings> {
        Ok(self.value(SETTINGS_KEY)?.unwrap_or_default())
    }

    /// Salva le impostazioni.
    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        if settings.sync_hour > 23 {
            return Err(StoreError::Invalid(
                "l'ora di sincronizzazione deve essere tra 0 e 23".into(),
            ));
        }
        self.set_value(SETTINGS_KEY, settings)
    }

    /// Valore JSON salvato con [`Store::set_value`] (es. stato della sincronizzazione).
    pub fn value<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let json: Option<String> = self
            .lock()
            .query_row("SELECT value FROM key_values WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?;
        json.map(|json| {
            // Il messaggio di serde può citare il contenuto: si riporta solo la posizione.
            serde_json::from_str(&json).map_err(|e| {
                StoreError::Invalid(format!(
                    "valore «{key}» non leggibile (riga {}, colonna {})",
                    e.line(),
                    e.column()
                ))
            })
        })
        .transpose()
    }

    /// Salva un valore JSON. Non usare per segreti o dati degli ospiti.
    pub fn set_value<T: Serialize + ?Sized>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value)
            .map_err(|e| StoreError::Invalid(format!("valore «{key}» non salvabile: {e}")))?;
        self.lock().execute(
            "INSERT INTO key_values (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, &json],
        )?;
        Ok(())
    }

    // --- arrivi ------------------------------------------------------------

    /// Inserisce (`id == None`) o aggiorna per intero un arrivo e ne restituisce l'id.
    pub fn save_arrival(&self, arrival: &Arrival) -> Result<i64> {
        check_json("ospiti", &arrival.guests_json)?;
        if let Some(outcome) = &arrival.outcome_json {
            check_json("esito", outcome)?;
        }
        let conn = self.lock();
        let account_exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM accounts WHERE id = ?1)",
            [arrival.account_id],
            |r| r.get(0),
        )?;
        if !account_exists {
            return Err(StoreError::NotFound {
                what: "account",
                id: arrival.account_id,
            });
        }
        let sql = if arrival.id.is_some() {
            "UPDATE arrivals SET account_id = :account, apartment_id = :apartment,
                guests_json = :guests, arrival_date = :date, status = :status,
                created_at = :created, sent_at = :sent, outcome_json = :outcome,
                anonymized = :anonymized, updated_at = :updated
             WHERE id = :id RETURNING id"
        } else {
            "INSERT INTO arrivals (id, account_id, apartment_id, guests_json, arrival_date,
                status, created_at, sent_at, outcome_json, anonymized, updated_at)
             VALUES (:id, :account, :apartment, :guests, :date, :status, :created, :sent,
                :outcome, :anonymized, :updated) RETURNING id"
        };
        conn.query_row(
            sql,
            named_params! {
                ":id": arrival.id,
                ":account": arrival.account_id,
                ":apartment": arrival.apartment_id,
                ":guests": arrival.guests_json,
                ":date": SqlDate(arrival.arrival_date),
                ":status": arrival.status,
                ":created": SqlTimestamp(arrival.created_at),
                ":sent": arrival.sent_at.map(SqlTimestamp),
                ":outcome": arrival.outcome_json,
                ":anonymized": is_anonymized(&arrival.guests_json),
                ":updated": SqlTimestamp(Timestamp::now()),
            },
            |row| row.get(0),
        )
        .optional()?
        .ok_or(StoreError::NotFound {
            what: "arrivo",
            id: arrival.id.unwrap_or_default(),
        })
    }

    /// Un arrivo, se esiste.
    pub fn arrival(&self, id: i64) -> Result<Option<Arrival>> {
        Ok(self
            .lock()
            .query_row(
                &format!("SELECT {ARRIVAL_COLUMNS} FROM arrivals WHERE id = ?1"),
                [id],
                arrival_from_row,
            )
            .optional()?)
    }

    /// Arrivi che soddisfano il filtro, dal più recente.
    pub fn arrivals(&self, filter: &ArrivalFilter) -> Result<Vec<Arrival>> {
        let mut conditions = vec!["1".to_owned()];
        let mut values: Vec<Box<dyn ToSql>> = Vec::new();
        let mut add = |condition: &str, value: Box<dyn ToSql>| {
            conditions.push(condition.to_owned());
            values.push(value);
        };
        if let Some(id) = filter.account_id {
            add("account_id = ?", Box::new(id));
        }
        if let Some(from) = filter.arrival_from {
            add("arrival_date >= ?", Box::new(SqlDate(from)));
        }
        if let Some(to) = filter.arrival_to {
            add("arrival_date <= ?", Box::new(SqlDate(to)));
        }
        if let Some(day) = filter.sent_on {
            add("sent_at >= ?", Box::new(SqlTimestamp(day_start(day)?)));
            let next = day.checked_add(1.day())?;
            add("sent_at < ?", Box::new(SqlTimestamp(day_start(next)?)));
        }
        if !filter.statuses.is_empty() {
            let marks = vec!["?"; filter.statuses.len()].join(", ");
            conditions.push(format!("status IN ({marks})"));
            for status in &filter.statuses {
                values.push(Box::new(*status));
            }
        }
        // In SQLite un limite negativo significa "nessun limite".
        values.push(Box::new(filter.limit.map_or(-1, i64::from)));

        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ARRIVAL_COLUMNS} FROM arrivals WHERE {}
             ORDER BY arrival_date DESC, id DESC LIMIT ?",
            conditions.join(" AND ")
        ))?;
        let rows = stmt.query_map(params_from_iter(values), arrival_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Elimina un arrivo; `false` se non esisteva.
    pub fn delete_arrival(&self, id: i64) -> Result<bool> {
        let conn = self.lock();
        let deleted = conn.execute("DELETE FROM arrivals WHERE id = ?1", [id])? > 0;
        if deleted {
            truncate_wal(&conn);
        }
        Ok(deleted)
    }

    /// Aggiorna stato ed esito (sostituito anche con `None`) di un arrivo.
    ///
    /// `sent_at` diventa l'ora corrente per `Sent`, `PartiallySent` e `Uncertain`
    /// e vuoto per `Draft` e `Failed`. Se l'arrivo era già `Sent` o `Uncertain`
    /// l'ora di invio originale resta: confermare un esito incerto non sposta il
    /// giorno della ricevuta.
    pub fn mark_arrival(
        &self,
        id: i64,
        status: ArrivalStatus,
        outcome: Option<&str>,
    ) -> Result<()> {
        if let Some(outcome) = outcome {
            check_json("esito", outcome)?;
        }
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (old_status, old_sent): (ArrivalStatus, Option<SqlTimestamp>) = tx
            .query_row(
                "SELECT status, sent_at FROM arrivals WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(StoreError::NotFound { what: "arrivo", id })?;
        let sent_at = match status {
            ArrivalStatus::Draft | ArrivalStatus::Failed => None,
            ArrivalStatus::Sent | ArrivalStatus::PartiallySent | ArrivalStatus::Uncertain => {
                old_sent
                    .filter(|_| {
                        matches!(old_status, ArrivalStatus::Sent | ArrivalStatus::Uncertain)
                    })
                    .or_else(|| Some(SqlTimestamp(Timestamp::now())))
            }
        };
        tx.execute(
            "UPDATE arrivals SET status = ?2, outcome_json = ?3, sent_at = ?4, updated_at = ?5
             WHERE id = ?1",
            params![id, status, outcome, sent_at, SqlTimestamp(Timestamp::now())],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Cancella i dati degli ospiti (e l'esito, che può citarli) dagli arrivi inviati
    /// prima dell'inizio di `sent_before` (Europe/Rome). Restituisce quanti ne ha trattati.
    ///
    /// Adempie all'obbligo di cancellazione dopo la ricevuta: chi chiama deve
    /// passare una data i cui giorni precedenti hanno già la ricevuta. Restano data,
    /// stato e numero di ospiti. Gli arrivi `PartiallySent` si conservano finché le
    /// righe scartate sono ancora inviabili (arrivo dal giorno prima di
    /// `sent_before`); quelli `Uncertain` finché l'utente non ne chiarisce l'esito.
    pub fn purge_guest_data(&self, sent_before: Date) -> Result<usize> {
        let cutoff = SqlTimestamp(day_start(sent_before)?);
        let still_sendable = SqlDate(sent_before.checked_sub(1.day())?);
        self.anonymize_where(
            "sent_at < ?1 AND (status = ?2 OR (status = ?3 AND arrival_date < ?4))",
            params![
                cutoff,
                ArrivalStatus::Sent,
                ArrivalStatus::PartiallySent,
                still_sendable
            ],
        )
    }

    /// Cancella i dati degli ospiti dalle bozze e dagli arrivi rifiutati con data di
    /// arrivo prima di `arrival_before` e non più modificati da allora. Restituisce
    /// quanti ne ha trattati.
    ///
    /// Il servizio accetta solo arrivi di oggi e di ieri: chi chiama deve passare una
    /// data oltre quel termine. Quelli `Uncertain` restano: potrebbero essere partiti.
    pub fn purge_unsent_guests(&self, arrival_before: Date) -> Result<usize> {
        self.anonymize_where(
            "arrival_date < ?1 AND updated_at < ?2 AND status IN (?3, ?4)",
            params![
                SqlDate(arrival_before),
                SqlTimestamp(day_start(arrival_before)?),
                ArrivalStatus::Draft,
                ArrivalStatus::Failed
            ],
        )
    }

    /// `condition` è sempre una costante di questo file, mai testo esterno.
    fn anonymize_where(&self, condition: &str, params: impl Params) -> Result<usize> {
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let expired: Vec<(i64, String)> = tx
            .prepare(&format!(
                "SELECT id, guests_json FROM arrivals WHERE anonymized = 0 AND {condition}"
            ))?
            .query_map(params, |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, guests) in &expired {
            tx.execute(
                "UPDATE arrivals SET guests_json = ?2, outcome_json = NULL, anonymized = 1
                 WHERE id = ?1",
                params![id, anonymize(guests)],
            )?;
        }
        tx.commit()?;
        // Anche senza nuovi arrivi: recupera una pulizia rinviata in precedenza.
        truncate_wal(&conn);
        Ok(expired.len())
    }

    // --- ricevute ------------------------------------------------------------

    /// Stato della ricevuta di un giorno; `None` se mai richiesta.
    pub fn receipt_state(&self, account_id: i64, date: Date) -> Result<Option<ReceiptState>> {
        Ok(self
            .lock()
            .query_row(
                "SELECT state FROM receipts WHERE account_id = ?1 AND date = ?2",
                params![account_id, SqlDate(date)],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Registra lo stato della ricevuta di un giorno, sostituendo il precedente.
    pub fn set_receipt_state(
        &self,
        account_id: i64,
        date: Date,
        state: ReceiptState,
        path: Option<&Path>,
    ) -> Result<()> {
        let path = path
            .map(|p| {
                p.to_str().ok_or_else(|| {
                    StoreError::Invalid("il percorso della ricevuta non è testo Unicode".into())
                })
            })
            .transpose()?;
        self.lock()
            .execute(
                "INSERT INTO receipts (account_id, date, state, path, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(account_id, date) DO UPDATE SET
                state = excluded.state, path = excluded.path, updated_at = excluded.updated_at",
                params![
                    account_id,
                    SqlDate(date),
                    state,
                    path,
                    SqlTimestamp(Timestamp::now())
                ],
            )
            .map_err(|e| match e.sqlite_error_code() {
                Some(ErrorCode::ConstraintViolation) => StoreError::NotFound {
                    what: "account",
                    id: account_id,
                },
                _ => e.into(),
            })?;
        Ok(())
    }

    /// Ricevute di un account, dalla più recente.
    pub fn receipts(&self, account_id: i64) -> Result<Vec<ReceiptRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT account_id, date, state, path, updated_at FROM receipts
             WHERE account_id = ?1 ORDER BY date DESC",
        )?;
        let rows = stmt.query_map([account_id], |r| {
            Ok(ReceiptRow {
                account_id: r.get(0)?,
                date: r.get::<_, SqlDate>(1)?.0,
                state: r.get(2)?,
                path: r.get::<_, Option<String>>(3)?.map(PathBuf::from),
                updated_at: r.get::<_, SqlTimestamp>(4)?.0,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // --- registro eventi -------------------------------------------------------

    /// Aggiunge un evento al registro e ne restituisce l'id.
    ///
    /// Se l'account nel frattempo è stato eliminato l'evento resta, senza account.
    pub fn log_event(&self, event: &Event) -> Result<i64> {
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO events (at, account_id, level, kind, message)
             VALUES (?1, (SELECT id FROM accounts WHERE id = ?2), ?3, ?4, ?5)",
            params![
                SqlTimestamp(event.at),
                event.account_id,
                event.level,
                event.kind,
                event.message
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute("DELETE FROM events WHERE id <= ?1", [id - MAX_EVENTS])?;
        tx.commit()?;
        Ok(id)
    }

    /// Ultimi `limit` eventi, dal più recente.
    pub fn events(&self, limit: u32) -> Result<Vec<Event>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, at, account_id, level, kind, message FROM events
             ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| {
            Ok(Event {
                id: r.get(0)?,
                at: r.get::<_, SqlTimestamp>(1)?.0,
                account_id: r.get(2)?,
                level: r.get(3)?,
                kind: r.get(4)?,
                message: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn account_from_row(row: &Row<'_>) -> rusqlite::Result<Account> {
    Ok(Account {
        id: row.get(0)?,
        label: row.get(1)?,
        username: row.get(2)?,
        kind: row.get(3)?,
        default_apartment: row.get(4)?,
    })
}

fn arrival_from_row(row: &Row<'_>) -> rusqlite::Result<Arrival> {
    Ok(Arrival {
        id: row.get(0)?,
        account_id: row.get(1)?,
        apartment_id: row.get(2)?,
        guests_json: row.get(3)?,
        arrival_date: row.get::<_, SqlDate>(4)?.0,
        status: row.get(5)?,
        created_at: row.get::<_, SqlTimestamp>(6)?.0,
        sent_at: row.get::<_, Option<SqlTimestamp>>(7)?.map(|t| t.0),
        outcome_json: row.get(8)?,
    })
}

/// Mezzanotte italiana del giorno indicato.
fn day_start(date: Date) -> Result<Timestamp> {
    Ok(date.in_tz(TIME_ZONE)?.timestamp())
}

/// Verifica la sintassi senza riportare il contenuto nell'errore.
fn check_json(what: &str, json: &str) -> Result<()> {
    serde_json::from_str::<serde::de::IgnoredAny>(json)
        .map(drop)
        .map_err(|_| StoreError::Invalid(format!("il campo {what} non è JSON valido")))
}

/// Attiva il WAL. Il cambio di modalità può fallire con "busy" senza attendere il
/// timeout di SQLite se un altro processo apre il database nello stesso momento.
fn enable_wal(conn: &Connection) -> Result<()> {
    let deadline = Instant::now() + BUSY_TIMEOUT;
    loop {
        // In memoria SQLite risponde "memory": non è un errore.
        match conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(())) {
            Err(e)
                if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy)
                    && Instant::now() < deadline =>
            {
                thread::sleep(BUSY_RETRY_DELAY);
            }
            result => return Ok(result?),
        }
    }
}

/// Porta lo schema all'ultima versione.
///
/// `rusqlite_migration` legge la versione fuori dalla transazione: se intanto un
/// altro processo ha migrato, il tentativo fallisce e va ripetuto dalla nuova versione.
fn migrate(conn: &mut Connection) -> Result<()> {
    let version = |conn: &Connection| -> rusqlite::Result<i64> {
        conn.pragma_query_value(None, "user_version", |r| r.get(0))
    };
    conn.set_transaction_behavior(TransactionBehavior::Immediate);
    loop {
        let before = version(conn)?;
        match migrations().to_latest(conn) {
            Err(_) if version(conn)? != before => {}
            result => return Ok(result?),
        }
    }
}

/// Svuota il WAL, dove resterebbero le versioni precedenti delle pagine cancellate.
///
/// La cancellazione è già confermata: un fallimento qui si segnala soltanto, e la
/// pulizia viene ripetuta alla prossima [`Store::purge_guest_data`].
fn truncate_wal(conn: &Connection) {
    match conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0)) {
        Ok(false) => {}
        Ok(true) => {
            tracing::warn!("pulizia del WAL rinviata: un altro processo sta usando il database");
        }
        Err(error) => tracing::warn!(%error, "pulizia del WAL non riuscita"),
    }
}

/// Su Unix il database è leggibile solo dal proprietario (WAL e SHM ereditano i permessi).
#[cfg(unix)]
fn restrict_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let file = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(fs::Permissions::from_mode(0o600))
}

/// Altrove valgono i permessi della cartella dati dell'utente.
#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
