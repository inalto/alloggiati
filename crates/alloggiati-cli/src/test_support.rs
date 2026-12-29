//! App con portachiavi in memoria e servizio SOAP finto locale.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use alloggiati_api::{Client, ClientConfig};
use alloggiati_app::{App, NullNotifier};
use alloggiati_store::{
    Account, AccountKind, Store,
    secrets::{Credentials, MemoryStore},
};
use jiff::{Timestamp, ToSpan};
use tempfile::TempDir;
use wiremock::{Mock, MockServer, Request, ResponseTemplate, matchers::method};

const OK: &str = "<esito>true</esito><ErroreCod/><ErroreDes/><ErroreDettaglio/>";
/// `%PDF-1.7` in base64.
const PDF: &str = "JVBERi0xLjc=";

/// Comportamento del servizio finto. L'utente `SBAGLIATO` è sempre rifiutato.
#[derive(Debug, Clone, Copy)]
pub enum Service {
    Working,
    WrongCredentials,
    ReceiptsDown,
    ReceiptsRefused,
}

pub struct Bench {
    pub app: App,
    server: MockServer,
    service: Arc<Mutex<Service>>,
    _dir: TempDir,
}

impl Bench {
    pub async fn new() -> Self {
        let server = MockServer::start().await;
        let service = Arc::new(Mutex::new(Service::Working));
        let shared = Arc::clone(&service);
        Mock::given(method("POST"))
            .respond_with(move |r: &Request| respond(*shared.lock().unwrap(), r))
            .mount(&server)
            .await;
        let client = Client::with_config(ClientConfig {
            endpoint: server.uri(),
            timeout: Duration::from_secs(5),
            max_retries: 0,
            retry_backoff: Duration::from_millis(1),
        })
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(
            Store::open_in_memory().unwrap(),
            Box::new(MemoryStore::new()),
            client,
            Arc::new(NullNotifier),
            dir.path(),
        )
        .with_receipt_pause(Duration::ZERO);
        Self {
            app,
            server,
            service,
            _dir: dir,
        }
    }

    pub fn set(&self, service: Service) {
        *self.service.lock().unwrap() = service;
    }

    pub async fn account(&self, username: &str) -> i64 {
        let account = Account {
            id: 0,
            label: "Casa di prova".into(),
            username: username.into(),
            kind: AccountKind::Single,
            default_apartment: None,
        };
        let credentials = Credentials::new("password-finta", "wskey-finta");
        self.app
            .save_account(&account, Some(credentials))
            .await
            .unwrap()
    }

    /// Corpi delle richieste ricevute per un'operazione.
    pub async fn calls(&self, operation: &str) -> Vec<String> {
        let requests = self.server.received_requests().await.unwrap();
        requests
            .iter()
            .filter(|r| operation_of(r) == operation)
            .map(|r| String::from_utf8(r.body.clone()).unwrap())
            .collect()
    }
}

fn operation_of(request: &Request) -> &str {
    let action = request.headers["SOAPAction"].to_str().unwrap();
    action.trim_matches('"').rsplit('/').next().unwrap()
}

fn refused(code: u16) -> String {
    format!(
        "<esito>false</esito><ErroreCod>{code}</ErroreCod><ErroreDes>ERRORE</ErroreDes><ErroreDettaglio/>"
    )
}

fn respond(service: Service, request: &Request) -> ResponseTemplate {
    let operation = operation_of(request);
    let body = String::from_utf8_lossy(&request.body);
    let content = match (operation, service) {
        ("GenerateToken", Service::WrongCredentials) => format!("<result>{}</result>", refused(4)),
        ("GenerateToken", _) if body.contains("SBAGLIATO") => {
            format!("<result>{}</result>", refused(4))
        }
        ("GenerateToken", _) => {
            let now = Timestamp::now();
            format!(
                "<GenerateTokenResult><issued>{now}</issued><expires>{}</expires>\
                 <token>T</token></GenerateTokenResult><result>{OK}</result>",
                now + 1.hour()
            )
        }
        ("Ricevuta", Service::ReceiptsDown) => return ResponseTemplate::new(503),
        ("Ricevuta", Service::ReceiptsRefused) => {
            format!("<RicevutaResult>{}</RicevutaResult>", refused(99))
        }
        ("Ricevuta", _) => format!("<RicevutaResult>{OK}</RicevutaResult><PDF>{PDF}</PDF>"),
        _ => format!("<{operation}Result>{OK}</{operation}Result>"),
    };
    ResponseTemplate::new(200).set_body_raw(
        format!(
            "<soap:Envelope xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\"><soap:Body>\
             <{operation}Response xmlns=\"AlloggiatiService\">{content}</{operation}Response>\
             </soap:Body></soap:Envelope>"
        ),
        "text/xml; charset=utf-8",
    )
}
