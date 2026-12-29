//! Ricevute, pianificazione e promemoria contro il servizio finto.

mod common;

use std::fs::{self, File};

use alloggiati_app::{AppError, DayOutcome, NotificationKind, ReminderKind, SubmitMode, TIME_ZONE};
use alloggiati_store::{AccountKind, Arrival, ArrivalStatus, ReceiptState, Settings, receipt_path};
use common::*;
use jiff::{Timestamp, ToSpan, ZonedDateTime, civil::Date};

/// Arrivo già inviato in un giorno passato.
fn sent(bench: &Bench, account_id: i64, day: Date, status: ArrivalStatus) -> i64 {
    let at = day.at(12, 0, 0, 0).in_tz(TIME_ZONE).unwrap().timestamp();
    let id = bench
        .app
        .store()
        .save_arrival(&Arrival {
            id: None,
            account_id,
            apartment_id: None,
            guests_json: "[{\"surname\":\"ROSSI\"}]".into(),
            arrival_date: day,
            status,
            created_at: at,
            sent_at: Some(at),
            outcome_json: None,
        })
        .unwrap();
    assert!(id > 0);
    id
}

fn state(bench: &Bench, day: Date) -> Option<ReceiptState> {
    bench.app.store().receipt_state(bench.account, day).unwrap()
}

fn anonymized(bench: &Bench, id: i64) -> bool {
    bench
        .app
        .store()
        .arrival(id)
        .unwrap()
        .unwrap()
        .is_anonymized()
}

fn settings(bench: &Bench, change: impl FnOnce(&mut Settings)) {
    let mut settings = bench.app.store().settings().unwrap();
    change(&mut settings);
    bench.app.store().save_settings(&settings).unwrap();
}

fn requested(bench: &Bench) -> Vec<Date> {
    bench
        .calls("Ricevuta")
        .iter()
        .map(|b| b.split_once("<Data>").unwrap().1[..10].parse().unwrap())
        .collect()
}

#[tokio::test]
async fn mixed_days_then_only_what_is_missing() {
    let bench = Bench::new().await;
    bench.receipt(days_ago(10), receipt_pdf());
    bench.receipt(days_ago(5), Reply::Status(503));
    bench.receipt(
        days_ago(4),
        Reply::Body(format!("<RicevutaResult>{OK}</RicevutaResult><PDF/>")),
    );
    bench.receipt(days_ago(3), receipt_error(99, "guasto"));
    // Giorno con invii noti ma senza ricevuta.
    let waiting = sent(&bench, bench.account, days_ago(7), ArrivalStatus::Sent);
    let covered = sent(&bench, bench.account, days_ago(10), ArrivalStatus::Sent);

    let report = bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap();
    let all: Vec<Date> = (1..=30).rev().map(days_ago).collect();
    assert_eq!(requested(&bench), all);
    assert_eq!(
        (report.downloaded, report.failed, report.complete),
        (1, 2, false)
    );
    let outcome = |day| report.days.iter().find(|d| d.date == day).unwrap().outcome;
    assert_eq!(outcome(days_ago(10)), DayOutcome::Downloaded);
    assert_eq!(outcome(days_ago(5)), DayOutcome::Failed);
    assert_eq!(outcome(days_ago(4)), DayOutcome::NoSubmissions);
    assert_eq!(outcome(days_ago(1)), DayOutcome::NotReady);
    assert_eq!(state(&bench, days_ago(10)), Some(ReceiptState::Downloaded));
    assert_eq!(state(&bench, days_ago(5)), Some(ReceiptState::Error));
    assert_eq!(state(&bench, days_ago(3)), Some(ReceiptState::Error));
    assert_eq!(state(&bench, days_ago(1)), None);
    let path = receipt_path(&bench.dir.path().join("ricevute"), "BA000001", days_ago(10));
    assert_eq!(fs::read(&path).unwrap(), PDF);

    // Cancellati solo i dati dei giorni prima del primo senza ricevuta.
    assert_eq!(report.purged, 1);
    assert!(anonymized(&bench, covered) && !anonymized(&bench, waiting));

    let notified = bench.notifications.take();
    assert_eq!(notified.len(), 1);
    assert_eq!(notified[0].kind, NotificationKind::ReceiptsDownloaded);

    // Secondo giro: errori, giorni con invii noti e ieri.
    bench.receipt(days_ago(5), receipt_pdf());
    bench.receipt(days_ago(3), receipt_pdf());
    bench.receipt(days_ago(7), receipt_pdf());
    let report = bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap();
    assert_eq!(requested(&bench)[30..], [7, 5, 3, 1].map(days_ago));
    assert!(report.complete);
    assert_eq!((report.downloaded, report.purged), (3, 1));
    assert!(anonymized(&bench, waiting));

    // Un PDF sparito dal disco viene riscaricato.
    fs::remove_file(&path).unwrap();
    bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap();
    assert_eq!(requested(&bench)[34..], [10, 1].map(days_ago));
    assert!(path.is_file());
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["days"][3]["outcome"], "notReady");
    assert_eq!(json["accountId"], bench.account);
}

#[tokio::test]
async fn wrong_credentials_stop_and_notify_once() {
    let bench = Bench::new().await;
    bench.queue(
        "GenerateToken",
        Reply::Body(format!("<result>{}</result>", refused(4, ""))),
    );
    let error = bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::Credentials(_)));
    for _ in 0..2 {
        let results = bench.app.sync_all().await;
        assert!(matches!(results[..], [(_, Err(AppError::SyncPaused))]));
    }
    assert_eq!(bench.calls("GenerateToken").len(), 1);
    assert!(bench.calls("Ricevuta").is_empty());
    let notified = bench.notifications.take();
    assert_eq!(notified.len(), 1);
    assert_eq!(notified[0].kind, NotificationKind::CredentialsRejected);
    let status = bench.app.sync_status(bench.account).unwrap();
    assert!(status.paused && status.last_success.is_none());
    let events = bench.app.store().events(10).unwrap();
    assert_eq!(events.iter().filter(|e| e.kind == "credentials").count(), 1);

    let account = bench.app.store().account(bench.account).unwrap().unwrap();
    bench
        .app
        .save_account(&account, Some(credentials()))
        .await
        .unwrap();
    bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap();
    assert_eq!(bench.calls("Ricevuta").len(), 30);
}

#[tokio::test]
async fn credentials_refused_halfway_keep_what_was_downloaded() {
    let bench = Bench::new().await;
    bench.receipt(days_ago(30), receipt_pdf());
    bench.receipt(days_ago(29), receipt_error(3, ""));
    let error = bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap_err();
    assert!(error.needs_credentials());
    assert_eq!(bench.calls("Ricevuta").len(), 2);
    assert_eq!(state(&bench, days_ago(30)), Some(ReceiptState::Downloaded));
    let kinds: Vec<_> = bench.notifications.take().iter().map(|n| n.kind).collect();
    assert_eq!(
        kinds,
        [
            NotificationKind::ReceiptsDownloaded,
            NotificationKind::CredentialsRejected
        ]
    );
}

#[tokio::test]
async fn unreachable_service_is_not_hammered() {
    let bench = Bench::new().await;
    for age in 1..=30 {
        bench.receipt(days_ago(age), Reply::Status(503));
    }
    for _ in 0..2 {
        let report = bench
            .app
            .sync_receipts(bench.account, today())
            .await
            .unwrap();
        assert!(!report.complete);
        assert_eq!(report.failed, 2);
    }
    assert_eq!(bench.calls("Ricevuta").len(), 4);
    assert!(
        bench
            .app
            .sync_status(bench.account)
            .unwrap()
            .last_error
            .is_some()
    );
    // Lo stesso problema compare una volta sola nel registro.
    assert_eq!(bench.app.store().events(10).unwrap().len(), 1);
    assert!(bench.notifications.take().is_empty());

    let bench = Bench::new().await;
    bench.receipt(days_ago(30), receipt_error(60, ""));
    let report = bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap();
    assert!(!report.complete);
    assert_eq!(bench.calls("Ricevuta").len(), 1);
}

#[tokio::test]
async fn expired_token_is_renewed_during_sync() {
    let bench = Bench::new().await;
    bench.app.session(bench.account).await.unwrap();
    bench.queue("Ricevuta", receipt_error(9, "Token non valido"));
    bench.receipt(days_ago(30), receipt_pdf());
    let report = bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap();
    assert!(report.complete);
    assert_eq!(report.downloaded, 1);
    let calls = bench.calls("Ricevuta");
    assert_eq!(calls.len(), 31);
    assert!(calls[0].contains(">T1<") && calls[1..].iter().all(|c| c.contains(">T2<")));
}

#[tokio::test]
async fn lock_file_excludes_other_processes() {
    let bench = Bench::new().await;
    let other = File::create(bench.dir.path().join("sync.lock")).unwrap();
    other.lock().unwrap();
    assert!(matches!(
        bench.app.sync_receipts(bench.account, today()).await,
        Err(AppError::SyncInProgress)
    ));
    assert!(bench.calls("Ricevuta").is_empty());
    drop(other);
    bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap();
}

#[tokio::test]
async fn guest_data_waits_for_every_account() {
    let bench = Bench::new().await;
    let other = bench
        .app
        .save_account(
            &account("BA000009", AccountKind::Single),
            Some(credentials()),
        )
        .await
        .unwrap();
    bench.receipt(days_ago(3), receipt_pdf());
    let mine = sent(&bench, bench.account, days_ago(3), ArrivalStatus::Sent);
    let theirs = sent(&bench, other, days_ago(3), ArrivalStatus::Sent);
    let uncertain = sent(&bench, bench.account, days_ago(3), ArrivalStatus::Uncertain);
    let old = sent(&bench, bench.account, days_ago(40), ArrivalStatus::Sent);

    bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap();
    assert!(!anonymized(&bench, mine) && anonymized(&bench, old));
    let results = bench.app.sync_all().await;
    assert!(results.iter().all(|(_, r)| r.is_ok()));
    assert!(anonymized(&bench, mine) && anonymized(&bench, theirs));
    assert!(!anonymized(&bench, uncertain));
}

#[tokio::test]
async fn purge_and_notification_follow_settings() {
    let bench = Bench::new().await;
    let custom = bench.dir.path().join("altrove");
    settings(&bench, |s| {
        s.purge_after_receipt = false;
        s.notify_receipts = false;
        s.receipts_dir = Some(custom.clone());
    });
    bench.receipt(days_ago(2), receipt_pdf());
    let id = sent(&bench, bench.account, days_ago(2), ArrivalStatus::Sent);
    let report = bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap();
    assert_eq!((report.downloaded, report.purged), (1, 0));
    assert!(!anonymized(&bench, id));
    assert!(bench.notifications.take().is_empty());
    assert!(receipt_path(&custom, "BA000001", days_ago(2)).is_file());
}

#[tokio::test]
async fn purge_works_without_synchronization_and_reaches_unsent_arrivals() {
    let bench = Bench::new().await;
    let draft = bench.draft(family()).await;
    let uncertain = sent(
        &bench,
        bench.account,
        days_ago(20),
        ArrivalStatus::Uncertain,
    );
    let covered = sent(&bench, bench.account, days_ago(3), ArrivalStatus::Sent);
    bench
        .app
        .store()
        .set_receipt_state(bench.account, days_ago(3), ReceiptState::Downloaded, None)
        .unwrap();
    assert_eq!(bench.app.purge_guests(today()).await.unwrap(), 1);
    assert!(anonymized(&bench, covered) && !anonymized(&bench, draft));

    settings(&bench, |s| s.purge_after_receipt = false);
    let later = today() + 8.days();
    assert_eq!(bench.app.purge_guests(later).await.unwrap(), 0);
    settings(&bench, |s| s.purge_after_receipt = true);
    assert_eq!(bench.app.purge_guests(later).await.unwrap(), 1);
    assert!(anonymized(&bench, draft) && !anonymized(&bench, uncertain));
    assert!(bench.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn ntfy_follows_settings_and_gets_only_generic_text() {
    let ntfy = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::path("/argomento-casuale"))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .mount(&ntfy)
        .await;
    let bench = Bench::new().await;
    settings(&bench, |s| {
        s.ntfy_server = ntfy.uri();
        s.ntfy_topic = Some("argomento-casuale".into());
    });
    bench.receipt(days_ago(2), receipt_pdf());
    bench
        .app
        .sync_receipts(bench.account, today())
        .await
        .unwrap();
    // La chiamata attende l'inoltro: anche la riga di comando può uscire subito.
    let requests = ntfy.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        String::from_utf8_lossy(&requests[0].body),
        NotificationKind::ReceiptsDownloaded.generic_text()
    );
    assert_eq!(bench.notifications.take().len(), 1);
}

fn rome(day: Date, hour: i8) -> ZonedDateTime {
    day.at(hour, 0, 0, 0).in_tz(TIME_ZONE).unwrap()
}

#[tokio::test]
async fn sync_is_due_once_a_day_after_the_hour() {
    let bench = Bench::new().await;
    let app = &bench.app;
    assert!(!app.sync_due(rome(today(), 8)));
    assert!(app.sync_due(rome(today(), 9)));
    // Il fuso del dispositivo non conta.
    let tokyo = rome(today(), 8).in_tz("Asia/Tokyo").unwrap();
    assert!(!app.sync_due(tokyo));

    app.sync_receipts(bench.account, today()).await.unwrap();
    let last = app
        .sync_status(bench.account)
        .unwrap()
        .last_success
        .unwrap();
    let last = last.in_tz(TIME_ZONE).unwrap();
    settings(&bench, |s| s.sync_hour = u8::try_from(last.hour()).unwrap());
    assert!(!app.sync_due(&last + 1.minute()));
    let tomorrow = last.date().tomorrow().unwrap();
    assert!(app.sync_due(rome(tomorrow, 23)));
    // Fatta prima dell'ora prevista: va ripetuta.
    if last.hour() < 23 {
        settings(&bench, |s| {
            s.sync_hour = u8::try_from(last.hour() + 1).unwrap()
        });
        assert!(app.sync_due(rome(last.date(), last.hour() + 1)));
    }
    settings(&bench, |s| s.auto_sync = false);
    assert!(!app.sync_due(rome(tomorrow, 23)));
}

#[tokio::test]
async fn paused_accounts_are_never_due() {
    let bench = Bench::new().await;
    bench.queue(
        "GenerateToken",
        Reply::Body(format!("<result>{}</result>", refused(6, ""))),
    );
    bench.app.sync_all().await;
    assert!(!bench.app.sync_due(rome(today(), 23)));
}

#[tokio::test]
async fn reminders_cover_drafts_and_receipts() {
    let bench = Bench::new().await;
    let draft = bench.draft(family()).await;
    let store = bench.app.store();
    sent(&bench, bench.account, days_ago(1), ArrivalStatus::Sent);
    sent(
        &bench,
        bench.account,
        days_ago(6),
        ArrivalStatus::PartiallySent,
    );
    sent(&bench, bench.account, days_ago(8), ArrivalStatus::Sent);
    store
        .set_receipt_state(bench.account, days_ago(8), ReceiptState::Downloaded, None)
        .unwrap();
    sent(&bench, bench.account, days_ago(28), ArrivalStatus::Sent);
    let uncertain = sent(&bench, bench.account, days_ago(2), ArrivalStatus::Uncertain);
    for age in [12, 26, 30] {
        store
            .set_receipt_state(bench.account, days_ago(age), ReceiptState::Error, None)
            .unwrap();
    }

    let now = Timestamp::now().in_tz(TIME_ZONE).unwrap();
    let reminders = bench.app.pending_reminders(now.clone());
    let found: Vec<_> = reminders
        .iter()
        .map(|r| (r.kind, r.date, r.arrival_id))
        .collect();
    assert_eq!(
        found,
        [
            (ReminderKind::DraftNotSent, today(), Some(draft)),
            (
                ReminderKind::UncertainSubmission,
                days_ago(2),
                Some(uncertain)
            ),
            (ReminderKind::ReceiptExpiring, days_ago(28), None),
            (ReminderKind::ReceiptExpiring, days_ago(26), None),
            (ReminderKind::ReceiptMissing, days_ago(6), None),
        ]
    );
    assert!(reminders[2].message.contains("2 giorni"));
    assert!(reminders.iter().all(|r| !r.message.contains("Rossi")));

    // La bozza appena creata non viene notificata, le altre una volta al giorno.
    let notified = bench.app.notify_reminders(now.clone()).await.unwrap();
    assert_eq!(notified.len(), 4);
    let sent = bench.notifications.take();
    assert_eq!(sent.len(), 3);
    assert!(sent[1].body.starts_with("2 ricevute"));
    assert!(
        bench
            .app
            .notify_reminders(now.clone())
            .await
            .unwrap()
            .is_empty()
    );
    let tomorrow = &now + 1.day();
    let again = bench.app.notify_reminders(tomorrow).await.unwrap();
    assert!(again.iter().any(|r| r.arrival_id == Some(draft)));

    bench
        .app
        .submit_arrival(draft, SubmitMode::TestThenSend)
        .await
        .unwrap();
    assert!(
        bench
            .app
            .pending_reminders(now.clone())
            .iter()
            .all(|r| r.kind != ReminderKind::DraftNotSent)
    );
    settings(&bench, |s| s.notify_reminders = false);
    let later = &now + 2.days();
    assert!(bench.app.notify_reminders(later).await.unwrap().is_empty());
}
