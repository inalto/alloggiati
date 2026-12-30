//! Comandi chiamati come fa l'interfaccia: nomi, argomenti e JSON restituito.
//! Il servizio è un indirizzo locale chiuso: nessuna richiesta esce dal computer.

use std::{sync::Arc, time::Duration};

use alloggiati_api::{Client, ClientConfig};
use alloggiati_app::{App, NullNotifier, today_in_rome};
use alloggiati_store::{Arrival, ArrivalStatus, Settings, Store, secrets::MemoryStore};
use jiff::Timestamp;
use serde_json::{Value, json};
use tauri::{
    Manager, WebviewWindow,
    ipc::{CallbackFn, InvokeBody},
    test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets},
    webview::InvokeRequest,
};
use tempfile::TempDir;

use crate::{
    backend::Backend,
    background::run_due,
    error::{UiError, UiResult},
};

struct Ui {
    app: tauri::App<MockRuntime>,
    window: WebviewWindow<MockRuntime>,
    data: TempDir,
}

impl Ui {
    fn new(app: UiResult<App>, data: TempDir) -> Self {
        let app = mock_builder()
            .manage(Backend::new(app))
            .invoke_handler(super::handler())
            .build(mock_context(noop_assets()))
            .unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        Self { app, window, data }
    }

    fn in_memory() -> Self {
        let client = Client::with_config(ClientConfig {
            endpoint: "http://127.0.0.1:1".into(),
            max_retries: 0,
            ..ClientConfig::default()
        })
        .unwrap();
        let data = tempfile::tempdir().unwrap();
        let app = App::new(
            Store::open_in_memory().unwrap(),
            Box::new(MemoryStore::new()),
            client,
            Arc::new(NullNotifier),
            data.path(),
        );
        Self::new(Ok(app), data)
    }

    fn send(&self, cmd: &str, body: InvokeBody) -> Result<Value, Value> {
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        get_ipc_response(
            &self.window,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: url.parse().unwrap(),
                body,
                headers: Default::default(),
                invoke_key: INVOKE_KEY.into(),
            },
        )
        .map(|body| body.deserialize().unwrap())
    }

    fn call(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        self.send(cmd, InvokeBody::Json(args))
    }

    fn store(&self) -> &Store {
        self.app.state::<Backend>().inner().app().unwrap().store()
    }

    fn add_account(&self) -> i64 {
        let saved = self
            .call(
                "save_account",
                json!({
                    "account": {"id": 0, "label": " ", "username": " BA000001 ", "kind": "single", "defaultApartment": 3},
                    "credentials": {"password": "p", "wskey": " w "},
                }),
            )
            .unwrap();
        assert_eq!(saved["label"], "BA000001");
        assert_eq!(saved["defaultApartment"], Value::Null);
        saved["id"].as_i64().unwrap()
    }
}

#[test]
fn accounts_are_checked_and_never_expose_credentials() {
    let ui = Ui::in_memory();
    let id = ui.add_account();
    let list = ui.call("list_accounts", json!({})).unwrap();
    assert_eq!(
        list,
        json!([{"id": id, "label": "BA000001", "username": "BA000001", "kind": "single", "defaultApartment": null}])
    );
    let account = |id: i64, username: &str| json!({"id": id, "label": "", "username": username, "kind": "single", "defaultApartment": null});
    for args in [
        json!({"account": account(0, "X")}),
        json!({"account": account(0, "X"), "credentials": {"password": "p", "wskey": " "}}),
        json!({"account": account(0, "ba000001"), "credentials": {"password": "p", "wskey": "w"}}),
        json!({"account": account(id, " ")}),
    ] {
        assert_eq!(
            ui.call("save_account", args).unwrap_err()["kind"],
            "invalid"
        );
    }
    let error = ui
        .call("login_check", json!({"accountId": id}))
        .unwrap_err();
    assert_eq!(error["kind"], "network");
    assert_eq!(
        ui.call("delete_account", json!({"accountId": id})),
        Ok(json!(true))
    );
}

#[test]
fn settings_are_cleaned_and_validated() {
    let ui = Ui::in_memory();
    let mut settings = ui.call("get_settings", json!({})).unwrap();
    settings["ntfyTopic"] = json!("  ");
    settings["ollamaUrl"] = json!("");
    let saved = ui
        .call("save_settings", json!({"settings": settings.clone()}))
        .unwrap();
    assert_eq!(saved["ntfyTopic"], Value::Null);
    assert_eq!(saved["ollamaUrl"], "http://localhost:11434");
    for (field, value) in [
        ("ntfyTopic", json!("con spazi")),
        ("ollamaUrl", json!("ftp://x")),
        ("ollamaModel", json!("vl:120b-cloud")),
        ("syncHour", json!(24)),
    ] {
        let mut wrong = settings.clone();
        wrong[field] = value;
        assert!(
            ui.call("save_settings", json!({"settings": wrong}))
                .is_err()
        );
    }
}

/// La cartella si sceglie solo dalla finestra di sistema, gestita da Rust.
#[test]
fn receipts_dir_cannot_be_set_by_the_interface() {
    let ui = Ui::in_memory();
    let chosen = ui.data.path().join("scelta");
    let mut settings = ui.call("get_settings", json!({})).unwrap();
    for dir in [r"\\host\condivisione", "/tmp/altrove", "relativa"] {
        settings["receiptsDir"] = json!(dir);
        let saved = ui
            .call("save_settings", json!({"settings": settings.clone()}))
            .unwrap();
        assert_eq!(saved["receiptsDir"], Value::Null);
    }
    let store = ui.store();
    store
        .save_settings(&Settings {
            receipts_dir: Some(chosen.clone()),
            ..store.settings().unwrap()
        })
        .unwrap();
    settings["receiptsDir"] = Value::Null;
    ui.call("save_settings", json!({"settings": settings}))
        .unwrap();
    assert_eq!(store.settings().unwrap().receipts_dir, Some(chosen));
    let reset = ui.call("reset_receipts_dir", json!({})).unwrap();
    assert_eq!(reset["receiptsDir"], Value::Null);
    assert_eq!(store.settings().unwrap().receipts_dir, None);
}

#[test]
fn open_arrivals_leave_out_what_is_settled() {
    let ui = Ui::in_memory();
    let account_id = ui.add_account();
    let today = today_in_rome().unwrap();
    let save = |status, guests: &str, resubmission: Option<i64>| {
        let report = resubmission.map(|id| {
            json!({"arrivalId": 1, "at": Timestamp::now(), "stage": "send", "status": "partiallySent",
                   "allAccepted": false, "rows": [], "error": null, "resubmission": id})
            .to_string()
        });
        ui.store()
            .save_arrival(&Arrival {
                id: None,
                account_id,
                apartment_id: None,
                guests_json: guests.into(),
                arrival_date: today,
                status,
                created_at: Timestamp::now(),
                sent_at: None,
                outcome_json: report,
            })
            .unwrap()
    };
    let resent = save(ArrivalStatus::Sent, "[{}]", None);
    let draft = save(ArrivalStatus::Draft, "[{}]", None);
    save(ArrivalStatus::PartiallySent, "[{}]", Some(resent));
    save(ArrivalStatus::Draft, r#"[{"anonymized":true}]"#, None);
    let pending = save(ArrivalStatus::PartiallySent, "[{}]", Some(draft));
    // Ospiti illeggibili: resta in elenco e si può eliminare.
    let broken = save(ArrivalStatus::Draft, r#"{"surname":1}"#, None);

    let list = |args| ui.call("list_arrivals", args).unwrap();
    let ids = |list: Value| -> Vec<i64> {
        let list = list.as_array().unwrap().iter();
        list.map(|a| a["id"].as_i64().unwrap()).collect()
    };
    assert_eq!(ids(list(json!({"open": true}))), [broken, pending, draft]);
    let limited = json!({"open": true, "filter": {"limit": 2}});
    assert_eq!(ids(list(limited)), [broken, pending]);
    assert_eq!(ids(list(json!({}))).len(), 6);
    let error = ui
        .call("get_arrival", json!({"arrivalId": broken}))
        .unwrap_err();
    assert_eq!(error["kind"], "invalid");
    let delete = |id: i64| ui.call("delete_arrival", json!({"arrivalId": id}));
    assert_eq!(delete(broken), Ok(json!(true)));
    assert_eq!(delete(resent).unwrap_err()["kind"], "notSendable");
}

/// Il giro automatico chiede se è ora solo dopo aver atteso la sincronizzazione in corso.
#[test]
fn due_tasks_do_not_repeat_a_running_sync() {
    let ui = Ui::in_memory();
    ui.add_account();
    let handle = ui.app.handle().clone();
    let set = |auto_sync| {
        let settings = Settings {
            auto_sync,
            sync_hour: 0,
            ..Settings::default()
        };
        ui.store().save_settings(&settings).unwrap();
    };
    set(true);
    tauri::async_runtime::block_on(async {
        let backend = handle.state::<Backend>();
        let syncing = backend.sync.lock().await;
        let waiting = handle.clone();
        let due = tauri::async_runtime::spawn(async move { run_due(&waiting).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        // Come se quella in corso fosse riuscita: non è più ora.
        set(false);
        drop(syncing);
        assert!(due.await.unwrap().unwrap().syncs.is_empty());
        set(true);
        assert_eq!(run_due(&handle).await.unwrap().syncs.len(), 1);
    });
}

#[test]
fn draft_goes_from_input_to_detail_and_submission_error() {
    let ui = Ui::in_memory();
    let account = ui.add_account();
    let today = today_in_rome().unwrap().to_string();
    let guest = json!({"guestType": "single", "nights": 2, "surname": "Rossi", "name": "Mario"});
    let draft = json!({"id": null, "accountId": account, "apartmentId": null, "arrivalDate": today, "guests": [guest]});
    let id = ui.call("save_draft", json!({"draft": draft})).unwrap();

    let list = ui.call("list_arrivals", json!({})).unwrap();
    assert_eq!(list[0]["firstGuest"], "Rossi Mario");
    assert_eq!(list[0]["guestCount"], 1);
    assert!(list[0].get("guests").is_none());
    let filter = json!({"filter": {"statuses": ["sent"]}});
    assert_eq!(ui.call("list_arrivals", filter), Ok(json!([])));

    let detail = ui.call("get_arrival", json!({"arrivalId": id})).unwrap();
    assert_eq!(detail["status"], "draft");
    assert_eq!(detail["guests"][0]["surname"], "Rossi");
    assert_eq!(detail["report"], Value::Null);

    let issues = ui
        .call(
            "check_guests",
            json!({"arrivalDate": today, "guests": [guest]}),
        )
        .unwrap();
    assert_eq!(
        issues[0],
        json!({"index": 0, "field": "sex", "message": "sesso: campo obbligatorio"})
    );
    let error = ui
        .call(
            "submit_arrival",
            json!({"arrivalId": id, "mode": "testOnly"}),
        )
        .unwrap_err();
    assert_eq!(error["kind"], "validation");
    assert_eq!(error["issues"], issues);

    let reminders = ui.call("list_reminders", json!({})).unwrap();
    assert_eq!(reminders[0]["kind"], "draftNotSent");
    assert_eq!(
        ui.call("delete_arrival", json!({"arrivalId": id})),
        Ok(json!(true))
    );
    let error = ui
        .call("get_arrival", json!({"arrivalId": id}))
        .unwrap_err();
    assert_eq!(error["kind"], "notFound");
}

#[test]
fn nothing_is_sent_while_the_app_is_being_replaced() {
    let ui = Ui::in_memory();
    let backend = ui.app.state::<Backend>();
    let submit = || {
        let args = json!({"arrivalId": 1, "mode": "testThenSend"});
        ui.call("submit_arrival", args).unwrap_err()["kind"].clone()
    };
    let installing = tauri::async_runtime::block_on(backend.submissions.write());
    assert_eq!(submit(), "busy");
    drop(installing);
    assert_eq!(submit(), "notFound");
}

#[test]
fn tables_are_searchable() {
    let ui = Ui::in_memory();
    let found = ui
        .call(
            "search_places",
            json!({"query": "roma", "kind": "comune", "validOn": "1980-01-01", "limit": 1}),
        )
        .unwrap();
    assert_eq!(found[0]["name"], "ROMA");
    let place = ui
        .call("get_place", json!({"code": found[0]["code"]}))
        .unwrap();
    assert_eq!(place, found[0]);
    assert_eq!(ui.call("get_place", json!({"code": "x"})), Ok(Value::Null));
    let types = ui.call("document_types", json!({})).unwrap();
    assert_eq!(types[0]["code"], "IDELE");
}

#[test]
fn receipts_and_sync_report_problems() {
    let ui = Ui::in_memory();
    let account = ui.add_account();
    assert_eq!(
        ui.call("list_receipts", json!({"accountId": account})),
        Ok(json!([]))
    );
    let args = json!({"accountId": account, "date": "2026-01-02"});
    for cmd in ["open_receipt", "read_receipt"] {
        assert_eq!(ui.call(cmd, args.clone()).unwrap_err()["kind"], "notFound");
    }
    let syncs = ui.call("sync_now", json!({"accountId": account})).unwrap();
    assert_eq!(syncs[0]["accountId"], account);
    assert_eq!(syncs[0]["error"]["kind"], "network");
    let status = ui
        .call("sync_status", json!({"accountId": account}))
        .unwrap();
    assert_eq!(status["paused"], false);
    assert!(status["lastError"].is_string());
}

#[test]
fn scan_reads_the_raw_body_and_explains_what_is_missing() {
    let ui = Ui::in_memory();
    let scan = || ui.send("scan_document", InvokeBody::Raw(vec![1, 2, 3]));
    assert_eq!(scan().unwrap_err()["kind"], "modelsMissing");
    assert_eq!(
        ui.call("ocr_status", json!({})).unwrap()["modelsPresent"],
        false
    );
    let mut settings = ui.call("get_settings", json!({})).unwrap();
    settings["ocrEnabled"] = json!(false);
    ui.call("save_settings", json!({"settings": settings.clone()}))
        .unwrap();
    assert_eq!(scan().unwrap_err()["kind"], "ocrDisabled");
    settings["ollamaEnabled"] = json!(true);
    settings["ollamaUrl"] = json!("http://127.0.0.1:1");
    ui.call("save_settings", json!({"settings": settings}))
        .unwrap();
    assert_eq!(scan().unwrap_err()["kind"], "image");
}

#[test]
fn startup_problems_reach_the_interface() {
    let ui = Ui::new(
        Err(UiError::new("secret", "Portachiavi bloccato")),
        tempfile::tempdir().unwrap(),
    );
    let info = ui.call("app_info", json!({})).unwrap();
    assert_eq!(info["startupError"]["kind"], "secret");
    assert_eq!(
        ui.call("list_accounts", json!({})).unwrap_err()["kind"],
        "secret"
    );
}
