//! Sessione e invio delle schedine contro il servizio finto.

mod common;

use alloggiati_app::{AppError, ArrivalDraft, SubmitMode, SubmitReport, SubmitStage};
use alloggiati_store::{
    AccountKind, ArrivalStatus,
    secrets::{Credentials, SecretStore},
};
use common::*;

async fn status(bench: &Bench, id: i64) -> ArrivalStatus {
    bench.app.store().arrival(id).unwrap().unwrap().status
}

fn saved_report(bench: &Bench, id: i64) -> SubmitReport {
    let arrival = bench.app.store().arrival(id).unwrap().unwrap();
    serde_json::from_str(&arrival.outcome_json.unwrap()).unwrap()
}

#[tokio::test]
async fn successful_submission() {
    let bench = Bench::new().await;
    let id = bench.draft(family()).await;
    let report = bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap();

    assert_eq!(report.status, ArrivalStatus::Sent);
    assert_eq!(report.stage, SubmitStage::Send);
    assert!(report.all_accepted && report.error.is_none());
    assert_eq!(saved_report(&bench, id), report);
    let arrival = bench.app.store().arrival(id).unwrap().unwrap();
    assert_eq!(arrival.status, ArrivalStatus::Sent);
    assert!(arrival.sent_at.is_some());

    // Un solo token per le due chiamate, righe da 168 e nessun appartamento.
    assert_eq!(bench.calls("GenerateToken").len(), 1);
    let sent = &bench.calls("Send")[0];
    assert!(sent.contains("<token>T1</token>") && !sent.contains("IdAppartamento"));
    let rows: Vec<&str> = sent
        .split("<string>")
        .skip(1)
        .map(|r| r.split_once("</string>").unwrap().0)
        .collect();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.len() == 168));
    assert!(rows[0].starts_with("17") && rows[1].starts_with("19"));

    let events = bench.app.store().events(10).unwrap();
    assert!(events.iter().any(|e| e.message == "Inviate 2 schedine"));
    assert!(events.iter().all(|e| !e.message.contains("Rossi")));
}

#[tokio::test]
async fn sent_arrival_cannot_be_sent_or_edited_again() {
    let bench = Bench::new().await;
    let id = bench.draft(vec![guest("single", "Mario")]).await;
    let (first, second) = tokio::join!(
        bench.app.submit_arrival(id, SubmitMode::TestThenSend),
        bench.app.submit_arrival(id, SubmitMode::TestThenSend),
    );
    // Una sola delle due prende il lock per prima, ma non è detto quale.
    let (sent, refused) = if first.is_ok() {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(sent.unwrap().status, ArrivalStatus::Sent);
    assert!(matches!(
        refused,
        Err(AppError::NotSendable {
            status: ArrivalStatus::Sent
        })
    ));
    assert_eq!(bench.calls("Send").len(), 1);

    let stale = ArrivalDraft {
        id: Some(id),
        account_id: bench.account,
        apartment_id: None,
        arrival_date: today(),
        guests: vec![],
    };
    assert!(matches!(
        bench.app.save_draft(stale).await,
        Err(AppError::NotSendable { .. })
    ));
    assert_eq!(status(&bench, id).await, ArrivalStatus::Sent);
}

#[tokio::test]
async fn row_refused_by_test_stops_the_submission() {
    let bench = Bench::new().await;
    let id = bench.draft(family()).await;
    let rows = [OK.to_owned(), refused(12, "Data di Arrivo Errata")];
    bench.queue("Test", batch("Test", &rows));
    let report = bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap();
    assert_eq!(report.stage, SubmitStage::Test);
    assert_eq!(report.status, ArrivalStatus::Failed);
    assert!(report.rows[0].ok && !report.rows[1].ok);
    assert!(
        report.rows[1]
            .message
            .as_ref()
            .unwrap()
            .contains("Data di Arrivo Errata")
    );
    assert!(bench.calls("Send").is_empty());
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["allAccepted"], false);
    assert_eq!(json["rows"][1]["error"]["code"], 12);

    // Corretto, si può inviare.
    let report = bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap();
    assert_eq!(report.status, ArrivalStatus::Sent);
}

#[tokio::test]
async fn test_only_never_sends() {
    let bench = Bench::new().await;
    let id = bench.draft(family()).await;
    let report = bench
        .app
        .submit_arrival(id, SubmitMode::TestOnly)
        .await
        .unwrap();
    assert!(report.all_accepted);
    assert_eq!(status(&bench, id).await, ArrivalStatus::Draft);
    assert!(bench.calls("Send").is_empty());
}

#[tokio::test]
async fn invalid_guests_never_reach_the_service() {
    let bench = Bench::new().await;
    let mut broken = guest("single", "");
    broken.nights = Some(31);
    let id = bench.draft(vec![broken]).await;
    let error = bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap_err();
    let json = serde_json::to_value(&error).unwrap();
    assert_eq!(json["kind"], "validation");
    assert_eq!(json["issues"][0]["field"], "name");
    assert_eq!(json["issues"][0]["index"], 0);
    assert!(bench.server.received_requests().await.unwrap().is_empty());
    assert_eq!(status(&bench, id).await, ArrivalStatus::Draft);
}

#[tokio::test]
async fn partial_acceptance_keeps_the_rejected_rows() {
    let bench = Bench::new().await;
    let id = bench
        .draft(vec![guest("single", "Mario"), guest("single", "Luca")])
        .await;
    let rows = [OK.to_owned(), refused(14, "Errore salvataggio")];
    bench.queue("Send", batch("Send", &rows));
    let report = bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap();
    assert_eq!(report.status, ArrivalStatus::PartiallySent);
    assert!(!report.all_accepted);
    assert!(matches!(
        bench.app.submit_arrival(id, SubmitMode::TestThenSend).await,
        Err(AppError::NotSendable { .. })
    ));

    let sent_at = bench.app.store().arrival(id).unwrap().unwrap().sent_at;
    let draft = bench.app.draft_from_rejected(id).await.unwrap();
    assert_eq!(bench.app.draft_from_rejected(id).await.unwrap(), draft);
    let created = bench.app.store().arrival(draft).unwrap().unwrap();
    assert_eq!(created.guest_count(), 1);
    assert!(created.guests_json.contains("Luca"));
    let original = bench.app.store().arrival(id).unwrap().unwrap();
    assert_eq!(original.sent_at, sent_at);
    assert_eq!(original.status, ArrivalStatus::PartiallySent);

    let report = bench
        .app
        .submit_arrival(draft, SubmitMode::TestThenSend)
        .await
        .unwrap();
    assert_eq!(report.status, ArrivalStatus::Sent);
    assert!(!bench.calls("Send")[1].contains("MARIO"));
}

#[tokio::test]
async fn timeout_on_send_is_uncertain_and_never_retried() {
    let bench = Bench::new().await;
    let id = bench.draft(family()).await;
    bench.queue("Send", Reply::Slow(String::new()));
    let report = bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap();
    assert_eq!(report.status, ArrivalStatus::Uncertain);
    assert!(report.error.as_ref().unwrap().contains("Analisi Invii"));
    assert_eq!(status(&bench, id).await, ArrivalStatus::Uncertain);
    assert!(matches!(
        bench.app.submit_arrival(id, SubmitMode::TestThenSend).await,
        Err(AppError::NotSendable {
            status: ArrivalStatus::Uncertain
        })
    ));
    assert_eq!(bench.calls("Send").len(), 1);

    bench.app.resolve_uncertain(id, false).await.unwrap();
    assert_eq!(status(&bench, id).await, ArrivalStatus::Draft);
    assert!(bench.app.resolve_uncertain(id, true).await.is_err());
}

#[tokio::test]
async fn ambiguous_send_answers_are_uncertain() {
    let result = |esito: String| Reply::Body(format!("<SendResult>{esito}</SendResult>"));
    let inconsistent = Reply::Body(format!(
        "<SendResult>{OK}</SendResult><result><SchedineValide>0</SchedineValide><Dettaglio>\
         <EsitoOperazioneServizio>{OK}</EsitoOperazioneServizio></Dettaglio></result>"
    ));
    for (reply, expected) in [
        (Reply::Status(502), ArrivalStatus::Uncertain),
        (result(refused(99, "")), ArrivalStatus::Uncertain),
        (result(OK.to_owned()), ArrivalStatus::Uncertain),
        (inconsistent, ArrivalStatus::Uncertain),
        (result(refused(60, "")), ArrivalStatus::Failed),
        (batch("Send", &[refused(12, "")]), ArrivalStatus::Failed),
    ] {
        let bench = Bench::new().await;
        let id = bench.draft(vec![guest("single", "Mario")]).await;
        bench.queue("Send", reply);
        let report = bench
            .app
            .submit_arrival(id, SubmitMode::TestThenSend)
            .await
            .unwrap();
        assert_eq!(report.status, expected);
        assert_eq!(status(&bench, id).await, expected);
        assert_eq!(bench.calls("Send").len(), 1);
    }
}

#[tokio::test]
async fn interrupted_send_is_left_uncertain() {
    let bench = Bench::new().await;
    let id = bench.draft(vec![guest("single", "Mario")]).await;
    bench.queue("Send", Reply::Slow(String::new()));
    let app = bench.app.clone();
    let task = tokio::spawn(async move { app.submit_arrival(id, SubmitMode::TestThenSend).await });
    while bench.calls("Send").is_empty() {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert_eq!(status(&bench, id).await, ArrivalStatus::Uncertain);
}

#[tokio::test]
async fn deleting_during_the_send_keeps_the_arrival() {
    for (reply, expected) in [
        (None, ArrivalStatus::Sent),
        (Some(Reply::Slow(String::new())), ArrivalStatus::Uncertain),
    ] {
        let bench = Bench::new().await;
        let id = bench.draft(vec![guest("single", "Mario")]).await;
        if let Some(reply) = reply {
            bench.queue("Send", reply);
        }
        let app = bench.app.clone();
        let task =
            tokio::spawn(async move { app.submit_arrival(id, SubmitMode::TestThenSend).await });
        while bench.calls("Test").is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        let deleted = bench.app.delete_arrival(id).await;
        assert!(matches!(deleted, Err(AppError::NotSendable { status }) if status == expected));
        assert_eq!(task.await.unwrap().unwrap().status, expected);
        assert_eq!(status(&bench, id).await, expected);
    }
}

#[tokio::test]
async fn only_unsent_arrivals_can_be_deleted() {
    let bench = Bench::new().await;
    let id = bench.draft(family()).await;
    assert!(bench.app.delete_arrival(id).await.unwrap());
    assert!(!bench.app.delete_arrival(id).await.unwrap());
}

#[tokio::test]
async fn network_failure_before_send_keeps_the_draft() {
    let bench = Bench::new().await;
    let id = bench.draft(vec![guest("single", "Mario")]).await;
    bench.queue("Test", Reply::Slow(String::new()));
    let error = bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), "network");
    assert_eq!(status(&bench, id).await, ArrivalStatus::Draft);
}

#[tokio::test]
async fn token_refused_by_the_service_is_renewed_once() {
    let bad_token = |op: &str| Reply::Body(format!("<{op}Result>{}</{op}Result>", refused(9, "")));
    let bench = Bench::new().await;
    let id = bench.draft(vec![guest("single", "Mario")]).await;
    bench.queue("Send", bad_token("Send"));
    let report = bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap();
    assert_eq!(report.status, ArrivalStatus::Sent);
    let sends = bench.calls("Send");
    assert_eq!(sends.len(), 2);
    assert!(sends[0].contains("<token>T1<") && sends[1].contains("<token>T2<"));

    // Rifiutato anche il secondo: ci si ferma.
    let id = bench.draft(vec![guest("single", "Mario")]).await;
    bench.queue("Test", bad_token("Test"));
    bench.queue("Test", bad_token("Test"));
    let error = bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), "service");
    assert_eq!(bench.calls("GenerateToken").len(), 3);
}

#[tokio::test]
async fn failed_token_renewal_during_send_restores_the_draft() {
    let bench = Bench::new().await;
    let id = bench.draft(vec![guest("single", "Mario")]).await;
    bench.app.session(bench.account).await.unwrap();
    bench.queue(
        "Send",
        Reply::Body(format!("<SendResult>{}</SendResult>", refused(9, ""))),
    );
    bench.queue("GenerateToken", Reply::Status(503));
    bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap_err();
    let arrival = bench.app.store().arrival(id).unwrap().unwrap();
    assert_eq!(arrival.status, ArrivalStatus::Draft);
    assert!(arrival.sent_at.is_none() && arrival.outcome_json.is_none());
}

#[tokio::test]
async fn token_is_cached_until_five_minutes_before_expiry() {
    let bench = Bench::new().await;
    let (a, b) = tokio::join!(
        bench.app.session(bench.account),
        bench.app.session(bench.account)
    );
    assert_eq!(a.unwrap(), b.unwrap());
    assert_eq!(bench.calls("GenerateToken").len(), 1);

    let bench = Bench::new().await;
    bench.token_minutes(4);
    for expected in 1..=2 {
        let session = bench.app.session(bench.account).await.unwrap();
        assert_eq!(session.token, format!("T{expected}"));
        assert!(!format!("{session:?}").contains(&format!("{:?}", session.token)));
        assert!(
            serde_json::to_value(&session)
                .unwrap()
                .get("token")
                .is_none()
        );
    }
}

#[tokio::test]
async fn login_check_always_uses_a_new_token() {
    let bench = Bench::new().await;
    bench.app.session(bench.account).await.unwrap();
    let info = bench.app.login_check(bench.account).await.unwrap();
    assert_eq!(info.username, "BA000001");
    assert_eq!(bench.calls("GenerateToken").len(), 2);
    assert_eq!(bench.calls("Authentication_Test").len(), 1);

    bench.queue(
        "GenerateToken",
        Reply::Body(format!("<result>{}</result>", refused(4, ""))),
    );
    let error = bench.app.login_check(bench.account).await.unwrap_err();
    assert_eq!(error.kind(), "credentials");
    assert!(bench.app.sync_status(bench.account).unwrap().paused);
    // Un accesso riuscito riattiva la sincronizzazione.
    bench.app.login_check(bench.account).await.unwrap();
    assert!(!bench.app.sync_status(bench.account).unwrap().paused);
}

#[tokio::test]
async fn apartments_account_needs_an_apartment() {
    let bench = Bench::with_kind(AccountKind::Apartments).await;
    let id = bench.draft(vec![guest("single", "Mario")]).await;
    assert!(matches!(
        bench.app.submit_arrival(id, SubmitMode::TestThenSend).await,
        Err(AppError::Invalid(_))
    ));
    let csv = "IDAPP;Descrizione;COMUNE;PROV;Indirizzo;Proprietario\n0;VILLA;ROMA;RM;VIA X;Y";
    bench.queue(
        "Tabella",
        Reply::Body(format!(
            "<TabellaResult>{OK}</TabellaResult><CSV>{csv}</CSV>"
        )),
    );
    let list = bench.app.refresh_apartments(bench.account).await.unwrap();
    assert_eq!(bench.app.apartments(bench.account).unwrap(), list);

    let mut account = bench.app.store().account(bench.account).unwrap().unwrap();
    account.default_apartment = Some(list[0].id);
    bench.app.save_account(&account, None).await.unwrap();
    let report = bench
        .app
        .submit_arrival(id, SubmitMode::TestThenSend)
        .await
        .unwrap();
    assert_eq!(report.status, ArrivalStatus::Sent);
    let sent = &bench.calls("GestioneAppartamenti_Send")[0];
    assert!(sent.contains("<IdAppartamento>0</IdAppartamento>"));
}

/// Portachiavi che rifiuta ogni scrittura.
struct ReadOnly;

impl SecretStore for ReadOnly {
    fn get(&self, _: &str) -> alloggiati_store::secrets::Result<Option<Credentials>> {
        Ok(None)
    }
    fn set(&self, _: &str, _: &Credentials) -> alloggiati_store::secrets::Result<()> {
        Err(alloggiati_store::secrets::SecretError::Unsupported)
    }
    fn delete(&self, _: &str) -> alloggiati_store::secrets::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn account_and_credentials_stay_aligned() {
    let bench = Bench::new().await;
    // Il nuovo nome utente eredita le credenziali; il token vecchio non vale più.
    bench.app.session(bench.account).await.unwrap();
    let mut renamed = bench.app.store().account(bench.account).unwrap().unwrap();
    renamed.username = "BA000002".into();
    bench.app.save_account(&renamed, None).await.unwrap();
    let session = bench.app.session(bench.account).await.unwrap();
    assert_eq!(session.username, "BA000002");
    assert!(bench.calls("GenerateToken")[1].contains("password-finta"));

    assert!(bench.app.delete_account(bench.account).await.unwrap());
    assert!(!bench.app.delete_account(bench.account).await.unwrap());
    let id = bench
        .app
        .save_account(&account("BA000002", AccountKind::Single), None)
        .await
        .unwrap();
    assert!(matches!(
        bench.app.session(id).await,
        Err(AppError::MissingCredentials { .. })
    ));

    // Se il portachiavi rifiuta, l'account non resta a metà.
    let app = alloggiati_app::App::new(
        alloggiati_store::Store::open_in_memory().unwrap(),
        Box::new(ReadOnly),
        alloggiati_api::Client::with_endpoint(bench.server.uri()).unwrap(),
        std::sync::Arc::new(alloggiati_app::NullNotifier),
        bench.dir.path(),
    );
    let new = account("BA000003", AccountKind::Single);
    assert!(matches!(
        app.save_account(&new, Some(credentials())).await,
        Err(AppError::Secret(_))
    ));
    assert!(app.store().accounts().unwrap().is_empty());
}

/// I comandi dell'interfaccia richiedono future `Send`.
#[test]
fn futures_are_send() {
    fn check<T: Send>(_: impl FnOnce(&'static alloggiati_app::App) -> T) {}
    check(|app| app.submit_arrival(1, SubmitMode::TestOnly));
    check(|app| app.sync_all());
    check(|app| app.login_check(1));
    check(|app| app.refresh_apartments(1));
    check(|app| app.draft_from_rejected(1));
}
