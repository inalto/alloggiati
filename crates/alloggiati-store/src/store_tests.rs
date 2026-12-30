use super::*;
use crate::types::{AccountKind, EventLevel};
use jiff::civil::date;

const GUESTS: &str = r#"[{"surname":"ROSSINIZ","name":"MARIO"},{"surname":"VERDIZZ"}]"#;
const DAY: Date = date(2026, 3, 7);

fn ts(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn account(username: &str) -> Account {
    Account {
        id: 0,
        label: "Casa".into(),
        username: username.into(),
        kind: AccountKind::Single,
        default_apartment: None,
    }
}

fn arrival(account_id: i64) -> Arrival {
    Arrival {
        id: None,
        account_id,
        apartment_id: Some(0),
        guests_json: GUESTS.into(),
        arrival_date: DAY,
        status: ArrivalStatus::Draft,
        created_at: ts("2026-03-07T10:00:00.123456789Z"),
        sent_at: None,
        outcome_json: None,
    }
}

fn sent(account_id: i64, status: ArrivalStatus, sent_at: &str) -> Arrival {
    Arrival {
        status,
        sent_at: Some(ts(sent_at)),
        outcome_json: Some(r#"[{"detail":"ROSSINIZ"}]"#.into()),
        ..arrival(account_id)
    }
}

fn store_with_account() -> (Store, i64) {
    let store = Store::open_in_memory().unwrap();
    let id = store.upsert_account(&account("BA000123")).unwrap();
    (store, id)
}

#[test]
fn store_is_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<Store>();
}

#[test]
fn open_migrates_uses_wal_and_persists() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("nuova").join("cartella");
    let id = Store::open(&data)
        .unwrap()
        .upsert_account(&account("u"))
        .unwrap();

    let store = Store::open(&data).unwrap();
    assert_eq!(store.accounts().unwrap()[0].id, id);
    let conn = store.lock();
    let mode: String = conn
        .pragma_query_value(None, "journal_mode", |r| r.get(0))
        .unwrap();
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!((mode.as_str(), version), ("wal", 2));
}

#[test]
fn database_from_newer_version_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    Store::open(dir.path())
        .unwrap()
        .lock()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    assert!(matches!(
        Store::open(dir.path()),
        Err(StoreError::Migration(_))
    ));
}

#[test]
fn account_crud() {
    let (store, id) = store_with_account();
    let updated = Account {
        id,
        label: "Mare".into(),
        username: "BA000999".into(),
        kind: AccountKind::Apartments,
        default_apartment: Some(3),
    };
    assert_eq!(store.upsert_account(&updated).unwrap(), id);
    assert_eq!(store.accounts().unwrap(), vec![updated.clone()]);
    assert_eq!(store.account(id).unwrap(), Some(updated));

    assert!(matches!(
        store.upsert_account(&account("ba000999")),
        Err(StoreError::DuplicateUsername(_))
    ));
    assert!(matches!(
        store.upsert_account(&account(" ")),
        Err(StoreError::Invalid(_))
    ));

    assert!(store.delete_account(id).unwrap());
    assert!(!store.delete_account(id).unwrap());
    assert_eq!(store.account(id).unwrap(), None);
}

#[test]
fn deleting_account_removes_its_data_only() {
    let (store, a) = store_with_account();
    let b = store.upsert_account(&account("altro")).unwrap();
    for id in [a, b] {
        store.save_arrival(&arrival(id)).unwrap();
        store
            .set_receipt_state(id, DAY, ReceiptState::Error, None)
            .unwrap();
        store
            .log_event(&Event::new(EventLevel::Info, "sync", Some(id), "ok"))
            .unwrap();
    }
    store.delete_account(a).unwrap();
    let left = store.arrivals(&ArrivalFilter::default()).unwrap();
    assert_eq!(left.iter().map(|x| x.account_id).collect::<Vec<_>>(), [b]);
    assert!(store.receipts(a).unwrap().is_empty());
    assert_eq!(store.receipts(b).unwrap().len(), 1);
    let owners: Vec<_> = store
        .events(10)
        .unwrap()
        .iter()
        .map(|e| e.account_id)
        .collect();
    assert_eq!(owners, [Some(b), None]);
}

#[test]
fn settings_default_round_trip_and_forward_compatibility() {
    let store = Store::open_in_memory().unwrap();
    let defaults = store.settings().unwrap();
    assert_eq!(defaults, Settings::default());
    assert_eq!(defaults.sync_hour, 9);
    assert!(defaults.purge_after_receipt);
    assert!(defaults.check_updates);

    let custom = Settings {
        receipts_dir: Some("ricevute".into()),
        sync_hour: 23,
        ntfy_topic: Some("t".into()),
        purge_after_receipt: false,
        check_updates: false,
        ..Settings::default()
    };
    store.save_settings(&custom).unwrap();
    assert_eq!(store.settings().unwrap(), custom);

    let invalid = Settings {
        sync_hour: 24,
        ..custom.clone()
    };
    assert!(matches!(
        store.save_settings(&invalid),
        Err(StoreError::Invalid(_))
    ));
    assert_eq!(store.settings().unwrap(), custom);

    // JSON scritto da un'altra versione: campi mancanti e sconosciuti.
    store
        .set_value(
            SETTINGS_KEY,
            &serde_json::json!({"syncHour": 7, "futuro": 1}),
        )
        .unwrap();
    assert_eq!(
        store.settings().unwrap(),
        Settings {
            sync_hour: 7,
            ..Settings::default()
        }
    );
}

#[test]
fn typed_values() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.value::<bool>("sync_paused").unwrap(), None);
    store.set_value("sync_paused", &true).unwrap();
    store.set_value("sync_paused", &false).unwrap();
    assert_eq!(store.value("sync_paused").unwrap(), Some(false));
    assert!(matches!(
        store.value::<Vec<u8>>("sync_paused"),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn arrival_crud() {
    let (store, account_id) = store_with_account();
    let mut a = arrival(account_id);
    let id = store.save_arrival(&a).unwrap();
    a.id = Some(id);
    assert_eq!(store.arrival(id).unwrap(), Some(a.clone()));

    a.guests_json = "[]".into();
    a.apartment_id = None;
    a.arrival_date = date(2026, 3, 8);
    assert_eq!(store.save_arrival(&a).unwrap(), id);
    assert_eq!(store.arrivals(&ArrivalFilter::default()).unwrap(), vec![a]);

    assert!(store.delete_arrival(id).unwrap());
    assert!(!store.delete_arrival(id).unwrap());
    assert_eq!(store.arrival(id).unwrap(), None);
}

#[test]
fn save_arrival_rejects_bad_input_without_leaking() {
    let (store, account_id) = store_with_account();
    let bad = Arrival {
        guests_json: "[ROSSINIZ".into(),
        ..arrival(account_id)
    };
    let err = store.save_arrival(&bad).unwrap_err();
    assert!(matches!(err, StoreError::Invalid(_)));
    assert!(!format!("{err:?} {err} {bad:?}").contains("ROSSINIZ"));

    let missing = Arrival {
        id: Some(77),
        ..arrival(account_id)
    };
    assert!(matches!(
        store.save_arrival(&missing),
        Err(StoreError::NotFound {
            what: "arrivo",
            id: 77
        })
    ));
    assert!(matches!(
        store.save_arrival(&arrival(99)),
        Err(StoreError::NotFound {
            what: "account",
            id: 99
        })
    ));
}

#[test]
fn arrivals_filter() {
    let (store, a) = store_with_account();
    let b = store.upsert_account(&account("altro")).unwrap();
    let draft = store.save_arrival(&arrival(a)).unwrap();
    // 23:30Z del 7 marzo = 00:30 dell'8 a Roma.
    let late = store
        .save_arrival(&sent(a, ArrivalStatus::Sent, "2026-03-07T23:30:00Z"))
        .unwrap();
    let failed = store
        .save_arrival(&Arrival {
            status: ArrivalStatus::Failed,
            arrival_date: date(2026, 3, 10),
            ..arrival(b)
        })
        .unwrap();
    let ids = |filter: ArrivalFilter| -> Vec<i64> {
        store
            .arrivals(&filter)
            .unwrap()
            .iter()
            .filter_map(|x| x.id)
            .collect()
    };
    let all = ArrivalFilter::default;

    assert_eq!(ids(all()), [failed, late, draft]);
    assert_eq!(
        ids(ArrivalFilter {
            limit: Some(1),
            ..all()
        }),
        [failed]
    );
    assert_eq!(
        ids(ArrivalFilter {
            account_id: Some(a),
            ..all()
        }),
        [late, draft]
    );
    assert_eq!(
        ids(ArrivalFilter {
            statuses: vec![ArrivalStatus::Draft, ArrivalStatus::Failed],
            ..all()
        }),
        [failed, draft]
    );
    assert_eq!(
        ids(ArrivalFilter {
            arrival_to: Some(DAY),
            ..all()
        }),
        [late, draft]
    );
    assert_eq!(
        ids(ArrivalFilter {
            arrival_from: Some(date(2026, 3, 8)),
            ..all()
        }),
        [failed]
    );
    assert_eq!(
        ids(ArrivalFilter {
            sent_on: Some(DAY),
            ..all()
        }),
        [0i64; 0]
    );
    assert_eq!(
        ids(ArrivalFilter {
            sent_on: Some(date(2026, 3, 8)),
            ..all()
        }),
        [late]
    );
    assert_eq!(
        ids(ArrivalFilter {
            account_id: Some(b),
            statuses: vec![ArrivalStatus::Sent],
            ..all()
        }),
        [0i64; 0]
    );
}

#[test]
fn mark_arrival_tracks_send_time() {
    let (store, account_id) = store_with_account();
    let id = store.save_arrival(&arrival(account_id)).unwrap();
    let get = || store.arrival(id).unwrap().unwrap();

    let before = Timestamp::now();
    store
        .mark_arrival(id, ArrivalStatus::Uncertain, Some(r#"{"e":1}"#))
        .unwrap();
    let uncertain = get();
    assert_eq!(uncertain.status, ArrivalStatus::Uncertain);
    assert_eq!(uncertain.outcome_json.as_deref(), Some(r#"{"e":1}"#));
    assert!(uncertain.sent_at.unwrap() >= before);

    store.mark_arrival(id, ArrivalStatus::Sent, None).unwrap();
    assert_eq!(get().sent_at, uncertain.sent_at);
    assert_eq!(get().outcome_json, None);

    store.mark_arrival(id, ArrivalStatus::Failed, None).unwrap();
    assert_eq!(get().sent_at, None);

    assert!(matches!(
        store.mark_arrival(id, ArrivalStatus::Sent, Some("{")),
        Err(StoreError::Invalid(_))
    ));
    assert_eq!(get().status, ArrivalStatus::Failed);
    assert!(matches!(
        store.mark_arrival(99, ArrivalStatus::Sent, None),
        Err(StoreError::NotFound { .. })
    ));
}

#[test]
fn purge_anonymizes_only_expired_sent_arrivals() {
    let (store, a) = store_with_account();
    let save = |x: &Arrival| store.save_arrival(x).unwrap();
    // Mezzanotte italiana dell'8 marzo = 23:00Z del 7.
    let before = save(&sent(a, ArrivalStatus::Sent, "2026-03-07T22:59:59Z"));
    let at_midnight = save(&sent(a, ArrivalStatus::Sent, "2026-03-07T23:00:00Z"));
    let uncertain = save(&sent(a, ArrivalStatus::Uncertain, "2026-03-01T10:00:00Z"));
    let draft = save(&arrival(a));
    let partial = save(&sent(
        a,
        ArrivalStatus::PartiallySent,
        "2026-03-07T10:00:00Z",
    ));
    let partial_old = save(&Arrival {
        arrival_date: date(2026, 3, 6),
        ..sent(a, ArrivalStatus::PartiallySent, "2026-03-07T10:00:00Z")
    });

    let cutoff = date(2026, 3, 8);
    assert_eq!(store.purge_guest_data(cutoff).unwrap(), 2);
    for id in [before, partial_old] {
        let purged = store.arrival(id).unwrap().unwrap();
        assert!(purged.is_anonymized());
        assert_eq!(purged.guest_count(), 2);
        assert_eq!(purged.outcome_json, None);
        assert!(purged.sent_at.is_some());
        assert_eq!(
            purged.guests_json,
            r#"[{"anonymized":true},{"anonymized":true}]"#
        );
    }
    for id in [at_midnight, uncertain, draft, partial] {
        let kept = store.arrival(id).unwrap().unwrap();
        assert_eq!(kept.guests_json, GUESTS);
        assert!(!kept.is_anonymized());
    }
    assert_eq!(store.purge_guest_data(cutoff).unwrap(), 0);
    assert_eq!(store.purge_guest_data(date(2026, 3, 9)).unwrap(), 2);
}

#[test]
fn purge_unsent_waits_for_the_date_and_the_last_change() {
    let (store, a) = store_with_account();
    let save = |status, arrival_date| {
        store
            .save_arrival(&Arrival {
                arrival_date,
                status,
                ..arrival(a)
            })
            .unwrap()
    };
    let draft = save(ArrivalStatus::Draft, DAY);
    let failed = save(ArrivalStatus::Failed, DAY);
    let on_limit = save(ArrivalStatus::Draft, date(2026, 3, 8));
    let uncertain = store
        .save_arrival(&sent(a, ArrivalStatus::Uncertain, "2026-03-07T10:00:00Z"))
        .unwrap();
    let limit = date(2026, 3, 8);
    // Appena modificati: per esempio un esito incerto riportato a bozza dopo giorni.
    assert_eq!(store.purge_unsent_guests(limit).unwrap(), 0);
    store
        .lock()
        .execute("UPDATE arrivals SET updated_at = 0", [])
        .unwrap();
    assert_eq!(store.purge_unsent_guests(limit).unwrap(), 2);
    for (id, expected) in [
        (draft, true),
        (failed, true),
        (on_limit, false),
        (uncertain, false),
    ] {
        let arrival = store.arrival(id).unwrap().unwrap();
        assert_eq!(arrival.is_anonymized(), expected);
        assert_eq!(arrival.guest_count(), 2);
    }
    assert_eq!(store.purge_unsent_guests(limit).unwrap(), 0);

    store
        .lock()
        .execute("UPDATE arrivals SET updated_at = 0", [])
        .unwrap();
    store
        .mark_arrival(uncertain, ArrivalStatus::Draft, None)
        .unwrap();
    assert_eq!(store.purge_unsent_guests(limit).unwrap(), 0);
}

/// I byte non devono sopravvivere né nel database né nel WAL.
#[test]
fn purge_and_delete_erase_bytes_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let account_id = store.upsert_account(&account("u")).unwrap();
    let on_disk = || {
        fs::read_dir(dir.path()).unwrap().any(|entry| {
            let path = entry.unwrap().path();
            // Il file -shm è bloccato da SQLite su Windows e contiene solo indici.
            !path.to_string_lossy().ends_with("-shm")
                && fs::read(&path)
                    .unwrap()
                    .windows(8)
                    .any(|w| w == b"ROSSINIZ")
        })
    };
    // Ospiti abbastanza lunghi da occupare anche pagine di overflow.
    let guests = format!("[{}]", vec![r#"{"surname":"ROSSINIZ"}"#; 1000].join(","));
    let record = Arrival {
        guests_json: guests,
        ..sent(account_id, ArrivalStatus::Sent, "2026-03-07T10:00:00Z")
    };

    store.save_arrival(&record).unwrap();
    assert!(on_disk());
    store.purge_guest_data(date(2026, 3, 8)).unwrap();
    assert!(!on_disk());

    let id = store.save_arrival(&record).unwrap();
    assert!(on_disk());
    store.delete_arrival(id).unwrap();
    assert!(!on_disk());
}

#[test]
fn receipts_upsert_and_order() {
    let (store, a) = store_with_account();
    assert_eq!(store.receipt_state(a, DAY).unwrap(), None);
    store
        .set_receipt_state(a, DAY, ReceiptState::Error, None)
        .unwrap();
    let path = Path::new("dir").join("ricevuta è.pdf");
    store
        .set_receipt_state(a, DAY, ReceiptState::Downloaded, Some(&path))
        .unwrap();
    store
        .set_receipt_state(a, date(2026, 3, 9), ReceiptState::NoSubmissions, None)
        .unwrap();

    assert_eq!(
        store.receipt_state(a, DAY).unwrap(),
        Some(ReceiptState::Downloaded)
    );
    let rows = store.receipts(a).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (rows[0].date, rows[0].state),
        (date(2026, 3, 9), ReceiptState::NoSubmissions)
    );
    assert_eq!(
        (rows[1].date, rows[1].path.as_deref()),
        (DAY, Some(path.as_path()))
    );
    assert!(
        store
            .set_receipt_state(99, DAY, ReceiptState::Error, None)
            .is_err()
    );
}

#[test]
fn events_are_ordered_and_capped() {
    let (store, a) = store_with_account();
    let mut event = Event::new(EventLevel::Warning, "sync", Some(a), "primo");
    let first = store.log_event(&event).unwrap();
    event.id = Some(first);
    assert_eq!(store.events(10).unwrap(), vec![event.clone()]);

    // Simula un registro lungo spostando in avanti la sequenza.
    store
        .lock()
        .execute(
            "UPDATE sqlite_sequence SET seq = ?1 WHERE name = 'events'",
            [MAX_EVENTS],
        )
        .unwrap();
    event.message = "ultimo".into();
    store.log_event(&event).unwrap();
    store.log_event(&event).unwrap();
    let messages: Vec<_> = store
        .events(10)
        .unwrap()
        .into_iter()
        .map(|e| e.message)
        .collect();
    assert_eq!(messages, ["ultimo", "ultimo"]);
    assert_eq!(store.events(1).unwrap().len(), 1);
}

#[test]
fn json_boundary_is_camel_case() {
    let value = serde_json::to_value(sent(
        1,
        ArrivalStatus::PartiallySent,
        "2026-03-07T10:00:00Z",
    ))
    .unwrap();
    assert_eq!(value["status"], "partiallySent");
    assert_eq!(value["arrivalDate"], "2026-03-07");
    assert!(value["guestsJson"].is_string());
}

/// App e CLI possono partire insieme su una cartella nuova.
#[test]
fn concurrent_first_open_migrates_once() {
    for _ in 0..20 {
        let dir = tempfile::tempdir().unwrap();
        let barrier = std::sync::Barrier::new(6);
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..6)
                .map(|n| {
                    let (dir, barrier) = (dir.path(), &barrier);
                    scope.spawn(move || {
                        barrier.wait();
                        let store = Store::open(dir)?;
                        store.upsert_account(&account(&format!("u{n}")))
                    })
                })
                .collect();
            for handle in handles {
                handle.join().unwrap().unwrap();
            }
        });
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(store.accounts().unwrap().len(), 6);
    }
}

/// Se un altro processo legge durante la cancellazione, il giro dopo ripulisce il WAL.
#[test]
fn purge_retries_a_postponed_wal_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    store.lock().busy_timeout(Duration::ZERO).unwrap();
    let account_id = store.upsert_account(&account("u")).unwrap();
    store
        .save_arrival(&sent(
            account_id,
            ArrivalStatus::Sent,
            "2026-03-07T10:00:00Z",
        ))
        .unwrap();
    let wal_has_guests = || {
        fs::read(dir.path().join("alloggiati.db-wal"))
            .unwrap()
            .windows(8)
            .any(|w| w == b"ROSSINIZ")
    };

    let other = Connection::open(dir.path().join(DB_FILE)).unwrap();
    other.execute_batch("BEGIN").unwrap();
    let _: i64 = other
        .query_row("SELECT count(*) FROM arrivals", [], |r| r.get(0))
        .unwrap();
    assert_eq!(store.purge_guest_data(date(2026, 3, 8)).unwrap(), 1);
    assert!(wal_has_guests());

    other.execute_batch("COMMIT").unwrap();
    assert_eq!(store.purge_guest_data(date(2026, 3, 8)).unwrap(), 0);
    assert!(!wal_has_guests());
}

#[test]
fn rows_for_a_missing_account_are_not_found() {
    let store = Store::open_in_memory().unwrap();
    let missing = |e: StoreError| {
        matches!(
            e,
            StoreError::NotFound {
                what: "account",
                id: 99
            }
        )
    };
    assert!(missing(
        store
            .set_receipt_state(99, DAY, ReceiptState::Error, None)
            .unwrap_err()
    ));
    // Un account eliminato durante una sync non deve far perdere l'evento.
    store
        .log_event(&Event::new(EventLevel::Error, "sync", Some(99), "errore"))
        .unwrap();
    assert_eq!(store.events(1).unwrap()[0].account_id, None);
}

#[test]
fn unreadable_value_error_does_not_quote_content() {
    let store = Store::open_in_memory().unwrap();
    store.set_value("chiave", "canale-privato").unwrap();
    let err = store.value::<u32>("chiave").unwrap_err();
    assert!(!format!("{err:?} {err}").contains("canale-privato"));
}
