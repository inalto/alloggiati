//! Servizio SOAP finto e app pronta all'uso: nessuna chiamata esce dal computer.

#![allow(dead_code)] // Ogni file di prova usa solo una parte di questo modulo.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use alloggiati_api::{Client, ClientConfig};
use alloggiati_app::{App, ArrivalDraft, GuestInput, Notification, Notifier, today_in_rome};
use alloggiati_store::{Account, AccountKind, Store, secrets::Credentials, secrets::MemoryStore};
use base64::{Engine, engine::general_purpose::STANDARD};
use jiff::{Timestamp, ToSpan, civil::Date};
use serde_json::json;
use tempfile::TempDir;
use wiremock::{Mock, MockServer, Request, ResponseTemplate, matchers::method};

pub const OK: &str = "<esito>true</esito><ErroreCod/><ErroreDes/><ErroreDettaglio/>";
pub const PDF: &[u8] = b"%PDF-1.7 ricevuta di prova";

/// Esito negativo con il codice indicato.
pub fn refused(code: u16, detail: &str) -> String {
    format!(
        "<esito>false</esito><ErroreCod>{code}</ErroreCod><ErroreDes>ERRORE_{code}</ErroreDes>\
         <ErroreDettaglio>{detail}</ErroreDettaglio>"
    )
}

/// Risposta programmata di un'operazione.
#[derive(Clone)]
pub enum Reply {
    /// Contenuto di `<Op>Response`.
    Body(String),
    /// Come `Body`, ma dopo il tempo massimo del client.
    Slow(String),
    Status(u16),
}

pub fn batch(operation: &str, rows: &[String]) -> Reply {
    let valid = rows.iter().filter(|r| r.contains("true")).count();
    let rows: String = rows
        .iter()
        .map(|r| format!("<EsitoOperazioneServizio>{r}</EsitoOperazioneServizio>"))
        .collect();
    Reply::Body(format!(
        "<{operation}Result>{OK}</{operation}Result><result><SchedineValide>{valid}</SchedineValide>\
         <Dettaglio>{rows}</Dettaglio></result>"
    ))
}

pub fn receipt_pdf() -> Reply {
    Reply::Body(format!(
        "<RicevutaResult>{OK}</RicevutaResult><PDF>{}</PDF>",
        STANDARD.encode(PDF)
    ))
}

pub fn receipt_error(code: u16, detail: &str) -> Reply {
    Reply::Body(format!(
        "<RicevutaResult>{}</RicevutaResult>",
        refused(code, detail)
    ))
}

/// Risposte programmate; in coda per operazione, poi quelle predefinite.
#[derive(Default)]
struct Script {
    queued: HashMap<String, Vec<Reply>>,
    receipts: HashMap<Date, Reply>,
    tokens: u32,
    token_minutes: Option<i64>,
    calls: Vec<(String, String)>,
}

impl Script {
    fn reply(&mut self, operation: &str, body: &str) -> Reply {
        self.calls.push((operation.to_owned(), body.to_owned()));
        if let Some(queue) = self.queued.get_mut(operation)
            && !queue.is_empty()
        {
            return queue.remove(0);
        }
        match operation {
            "GenerateToken" => {
                self.tokens += 1;
                let now = Timestamp::now();
                let expires = now + self.token_minutes.unwrap_or(60).minutes();
                Reply::Body(format!(
                    "<GenerateTokenResult><issued>{now}</issued><expires>{expires}</expires>\
                     <token>T{}</token></GenerateTokenResult><result>{OK}</result>",
                    self.tokens
                ))
            }
            "Ricevuta" => {
                let (_, rest) = body.split_once("<Data>").unwrap();
                let date: Date = rest[..10].parse().unwrap();
                self.receipts
                    .get(&date)
                    .cloned()
                    .unwrap_or_else(|| receipt_error(51, "Nessuna ricevuta"))
            }
            "Authentication_Test" => Reply::Body(format!(
                "<Authentication_TestResult>{OK}</Authentication_TestResult>"
            )),
            _ => {
                let rows = body.matches("<string>").count();
                batch(operation, &vec![OK.to_owned(); rows])
            }
        }
    }
}

#[derive(Default)]
pub struct Recorder(Mutex<Vec<Notification>>);

impl Recorder {
    pub fn take(&self) -> Vec<Notification> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

impl Notifier for Recorder {
    fn notify(&self, n: Notification) {
        self.0.lock().unwrap().push(n);
    }
}

pub struct Bench {
    pub app: App,
    pub account: i64,
    pub notifications: Arc<Recorder>,
    pub dir: TempDir,
    pub server: MockServer,
    script: Arc<Mutex<Script>>,
}

impl Bench {
    pub async fn new() -> Self {
        Self::with_kind(AccountKind::Single).await
    }

    pub async fn with_kind(kind: AccountKind) -> Self {
        let server = MockServer::start().await;
        let script = Arc::new(Mutex::new(Script::default()));
        let shared = Arc::clone(&script);
        Mock::given(method("POST"))
            .respond_with(move |request: &Request| respond(&shared, request))
            .mount(&server)
            .await;
        let client = Client::with_config(ClientConfig {
            endpoint: server.uri(),
            timeout: Duration::from_millis(1500),
            max_retries: 0,
            retry_backoff: Duration::from_millis(1),
        })
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let notifications = Arc::new(Recorder::default());
        let app = App::new(
            Store::open_in_memory().unwrap(),
            Box::new(MemoryStore::new()),
            client,
            notifications.clone(),
            dir.path(),
        )
        .with_receipt_pause(Duration::ZERO);
        let account = app
            .save_account(&account("BA000001", kind), Some(credentials()))
            .await
            .unwrap();
        Self {
            app,
            account,
            notifications,
            dir,
            server,
            script,
        }
    }

    /// Accoda una risposta per la prossima chiamata dell'operazione.
    pub fn queue(&self, operation: &str, reply: Reply) {
        let mut script = self.script.lock().unwrap();
        script
            .queued
            .entry(operation.to_owned())
            .or_default()
            .push(reply);
    }

    pub fn receipt(&self, date: Date, reply: Reply) {
        self.script.lock().unwrap().receipts.insert(date, reply);
    }

    pub fn token_minutes(&self, minutes: i64) {
        self.script.lock().unwrap().token_minutes = Some(minutes);
    }

    /// Corpi delle chiamate ricevute per un'operazione.
    pub fn calls(&self, operation: &str) -> Vec<String> {
        let script = self.script.lock().unwrap();
        script
            .calls
            .iter()
            .filter(|(op, _)| op == operation)
            .map(|(_, body)| body.clone())
            .collect()
    }

    pub async fn draft(&self, guests: Vec<GuestInput>) -> i64 {
        self.app
            .save_draft(ArrivalDraft {
                id: None,
                account_id: self.account,
                apartment_id: None,
                arrival_date: today(),
                guests,
            })
            .await
            .unwrap()
    }
}

fn respond(script: &Mutex<Script>, request: &Request) -> ResponseTemplate {
    let action = request.headers["SOAPAction"].to_str().unwrap();
    let operation = action
        .trim_matches('"')
        .strip_prefix("AlloggiatiService/")
        .unwrap()
        .to_owned();
    let body = String::from_utf8(request.body.clone()).unwrap();
    let reply = script.lock().unwrap().reply(&operation, &body);
    let (content, delay) = match reply {
        Reply::Status(status) => return ResponseTemplate::new(status),
        Reply::Body(content) => (content, Duration::ZERO),
        Reply::Slow(content) => (content, Duration::from_secs(4)),
    };
    let xml = format!(
        "<soap:Envelope xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\"><soap:Body>\
         <{operation}Response xmlns=\"AlloggiatiService\">{content}</{operation}Response>\
         </soap:Body></soap:Envelope>"
    );
    ResponseTemplate::new(200)
        .set_body_raw(xml, "text/xml; charset=utf-8")
        .set_delay(delay)
}

pub fn account(username: &str, kind: AccountKind) -> Account {
    Account {
        id: 0,
        label: "Casa di prova".into(),
        username: username.into(),
        kind,
        default_apartment: None,
    }
}

pub fn credentials() -> Credentials {
    Credentials::new("password-finta", "wskey-finta")
}

pub fn today() -> Date {
    today_in_rome().unwrap()
}

pub fn days_ago(days: i32) -> Date {
    today() - days.days()
}

/// Ospite completo del tipo indicato (nome JSON).
pub fn guest(guest_type: &str, name: &str) -> GuestInput {
    serde_json::from_value(json!({
        "guestType": guest_type, "nights": 2, "surname": "Rossi", "name": name,
        "sex": "male", "birthDate": "1980-05-01", "birthComune": "412058091",
        "birthState": "100000100", "citizenship": "100000100",
        "document": {"docType": "IDELE", "number": "CA00000AA", "issuePlace": "412058091"}
    }))
    .unwrap()
}

pub fn family() -> Vec<GuestInput> {
    vec![guest("familyHead", "Mario"), guest("familyMember", "Anna")]
}
