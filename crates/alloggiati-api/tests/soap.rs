//! Prove del client contro un server HTTP locale: nessuna chiamata esce dal computer.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use alloggiati_api::{
    ApiError, Client, ClientConfig, DEFAULT_ENDPOINT, ErrorKind, MAX_RECORDS, NewApartment,
    RowOutcome, ServiceError, TableKind,
};
use jiff::civil::date;
use wiremock::matchers::{header, method};
use wiremock::{Mock, MockServer, ResponseTemplate};

const OK: &str = "<esito>true</esito><ErroreCod/><ErroreDes/><ErroreDettaglio/>";
const BAD_TOKEN: &str = "<esito>false</esito><ErroreCod>9</ErroreCod>\
    <ErroreDes>ERRORE_AUTENTICAZIONE</ErroreDes>\
    <ErroreDettaglio>Token non valido:Utente non valido</ErroreDettaglio>";
const RETRIES: u32 = 2;

fn config(endpoint: String) -> ClientConfig {
    ClientConfig {
        endpoint,
        timeout: Duration::from_secs(10),
        max_retries: RETRIES,
        retry_backoff: Duration::from_millis(1),
    }
}

fn client(server: &MockServer) -> Client {
    Client::with_config(config(server.uri())).unwrap()
}

/// Client con timeout breve, per le prove contro un server lento.
fn impatient_client(server: &MockServer) -> Client {
    Client::with_config(ClientConfig {
        timeout: Duration::from_millis(250),
        ..config(server.uri())
    })
    .unwrap()
}

fn envelope(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <soap:Envelope xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><soap:Body>{body}</soap:Body></soap:Envelope>"
    )
}

/// `<Op>Response` con il contenuto indicato.
fn reply(operation: &str, content: &str) -> String {
    envelope(&format!(
        "<{operation}Response xmlns=\"AlloggiatiService\">{content}</{operation}Response>"
    ))
}

fn xml(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body, "text/xml; charset=utf-8")
}

/// Server che risponde solo a POST con gli header SOAP 1.1 dell'operazione.
async fn serve(operation: &str, response: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("Content-Type", "text/xml; charset=utf-8"))
        .and(header(
            "SOAPAction",
            format!("\"AlloggiatiService/{operation}\"").as_str(),
        ))
        .respond_with(response)
        .mount(&server)
        .await;
    server
}

async fn request_count(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().len()
}

/// Verifica che sia arrivata una sola richiesta, con esattamente quel body.
async fn assert_sent(server: &MockServer, operation: &str, content: &str) {
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let expected = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <soap:Envelope xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\"><soap:Body>\
         <{operation} xmlns=\"AlloggiatiService\">{content}</{operation}></soap:Body></soap:Envelope>"
    );
    assert_eq!(String::from_utf8_lossy(&requests[0].body), expected);
}

fn records(rows: &[&str]) -> Vec<String> {
    rows.iter().map(|row| format!("{row:<168}")).collect()
}

fn service_error(result: Result<impl std::fmt::Debug, ApiError>) -> ServiceError {
    match result {
        Err(ApiError::Service(error)) => error,
        other => panic!("atteso un errore del servizio, ottenuto {other:?}"),
    }
}

// --- GenerateToken ---------------------------------------------------------

#[tokio::test]
async fn generate_token_parses_seven_decimals_and_offset() {
    let body = reply(
        "GenerateToken",
        &format!(
            "<GenerateTokenResult><issued>2021-11-12T13:13:47.1540692+01:00</issued>\
             <expires>2021-11-12T14:13:47.1540692+01:00</expires><token>abc+/=</token>\
             </GenerateTokenResult><result>{OK}</result>"
        ),
    );
    let server = serve("GenerateToken", xml(200, &body)).await;

    let token = client(&server)
        .generate_token("XX000000", " p&ss<w>\"'ò ", "key==")
        .await
        .unwrap();

    assert_eq!(token.token, "abc+/=");
    assert_eq!(
        token.issued,
        "2021-11-12T12:13:47.1540692Z".parse().unwrap()
    );
    assert_eq!(token.issued.subsec_nanosecond(), 154_069_200);
    assert_eq!(token.expires.duration_since(token.issued).as_secs(), 3600);
    assert!(!format!("{token:?}").contains("abc"));
    assert_sent(
        &server,
        "GenerateToken",
        "<Utente>XX000000</Utente><Password> p&amp;ss&lt;w&gt;\"'ò </Password><WsKey>key==</WsKey>",
    )
    .await;
}

#[tokio::test]
async fn generate_token_refused_without_token_info() {
    let body = reply(
        "GenerateToken",
        "<result><esito>false</esito><ErroreCod>1</ErroreCod>\
         <ErroreDes>UTENTE_INESISTENTE</ErroreDes><ErroreDettaglio/></result>",
    );
    let server = serve("GenerateToken", xml(200, &body)).await;

    let error = service_error(client(&server).generate_token("NO", "p", "k").await);

    assert_eq!(
        error,
        ServiceError {
            code: Some(1),
            description: "UTENTE_INESISTENTE".into(),
            detail: String::new(),
        }
    );
    assert_eq!(error.kind(), ErrorKind::Credentials);
    // Credenziali errate: mai un secondo tentativo.
    assert_eq!(request_count(&server).await, 1);
}

#[tokio::test]
async fn generate_token_success_without_token_info_is_malformed() {
    let body = reply("GenerateToken", &format!("<result>{OK}</result>"));
    let server = serve("GenerateToken", xml(200, &body)).await;
    let result = client(&server).generate_token("u", "p", "k").await;
    assert!(
        matches!(&result, Err(ApiError::Malformed(m)) if m.contains("GenerateTokenResult")),
        "{result:?}"
    );
}

// --- Authentication_Test ---------------------------------------------------

#[tokio::test]
async fn authentication_test_success() {
    let body = reply(
        "Authentication_Test",
        &format!("<Authentication_TestResult>{OK}</Authentication_TestResult>"),
    );
    let server = serve("Authentication_Test", xml(200, &body)).await;
    client(&server)
        .authentication_test("XX000000", "T")
        .await
        .unwrap();
    assert_sent(
        &server,
        "Authentication_Test",
        "<Utente>XX000000</Utente><token>T</token>",
    )
    .await;
}

#[tokio::test]
async fn authentication_test_with_invalid_token() {
    let body = reply(
        "Authentication_Test",
        &format!("<Authentication_TestResult>{BAD_TOKEN}</Authentication_TestResult>"),
    );
    let server = serve("Authentication_Test", xml(200, &body)).await;
    let error = service_error(client(&server).authentication_test("u", "x").await);
    assert_eq!(error.code, Some(9));
    assert_eq!(error.kind(), ErrorKind::TokenInvalid);
    assert_eq!(error.detail, "Token non valido:Utente non valido");
    assert_eq!(request_count(&server).await, 1);
}

// --- Test / Send -----------------------------------------------------------

#[tokio::test]
async fn test_reports_mixed_rows_from_the_manual() {
    let body = reply(
        "Test",
        &format!(
            "\n  <TestResult>{OK}</TestResult>\n  <result>\n    <SchedineValide>1</SchedineValide>\n    <Dettaglio>\n\
             <EsitoOperazioneServizio><esito>false</esito><ErroreCod>11</ErroreCod>\
             <ErroreDes>SCHEDINA_FORMATO_NON_CORRETTO</ErroreDes>\
             <ErroreDettaglio>Dimensione Riga errata</ErroreDettaglio></EsitoOperazioneServizio>\n\
             <EsitoOperazioneServizio>{OK}</EsitoOperazioneServizio>\n\
             <EsitoOperazioneServizio><esito>false</esito><ErroreCod>12</ErroreCod>\
             <ErroreDes>SCHEDINA_CAMPO_NON_CORRETTO</ErroreDes>\
             <ErroreDettaglio>Data di Arrivo Errata</ErroreDettaglio></EsitoOperazioneServizio>\n\
             </Dettaglio>\n  </result>\n"
        ),
    );
    let server = serve("Test", xml(200, &body)).await;
    let rows = records(&["17ROSSI & <FIGLI>", "19ROSSI", "19D'ANGELO"]);

    let outcome = client(&server)
        .test("XX000000", "T", &rows, None)
        .await
        .unwrap();

    let failed = |code, description: &str, detail: &str| RowOutcome {
        ok: false,
        error: Some(ServiceError {
            code: Some(code),
            description: description.into(),
            detail: detail.into(),
        }),
    };
    assert_eq!(outcome.valid_count, 1);
    assert_eq!(
        outcome.rows,
        [
            failed(
                11,
                "SCHEDINA_FORMATO_NON_CORRETTO",
                "Dimensione Riga errata"
            ),
            RowOutcome {
                ok: true,
                error: None
            },
            failed(12, "SCHEDINA_CAMPO_NON_CORRETTO", "Data di Arrivo Errata"),
        ]
    );
    let json = serde_json::to_value(&outcome).unwrap();
    assert_eq!(json["validCount"], 1);
    assert_eq!(json["rows"][2]["error"]["code"], 12);

    // Gli spazi finali di ogni riga arrivano intatti.
    let expected: String = [
        format!("17ROSSI &amp; &lt;FIGLI&gt;{}", " ".repeat(151)),
        format!("19ROSSI{}", " ".repeat(161)),
        format!("19D'ANGELO{}", " ".repeat(158)),
    ]
    .iter()
    .map(|row| format!("<string>{row}</string>"))
    .collect();
    assert_sent(
        &server,
        "Test",
        &format!(
            "<Utente>XX000000</Utente><token>T</token><ElencoSchedine>{expected}</ElencoSchedine>"
        ),
    )
    .await;
}

/// Risposta positiva a una riga per `Test`, `Send` e varianti appartamenti.
fn one_valid_row(operation: &str) -> String {
    reply(
        operation,
        &format!(
            "<{operation}Result>{OK}</{operation}Result><result><SchedineValide>1</SchedineValide>\
             <Dettaglio><EsitoOperazioneServizio>{OK}</EsitoOperazioneServizio></Dettaglio></result>"
        ),
    )
}

#[tokio::test]
async fn send_success() {
    let server = serve("Send", xml(200, &one_valid_row("Send"))).await;
    let rows = records(&["16ROSSI"]);
    let outcome = client(&server).send("u", "T", &rows, None).await.unwrap();
    assert_eq!(outcome.valid_count, 1);
    assert!(outcome.rows[0].ok);
    assert_sent(
        &server,
        "Send",
        &format!(
            "<Utente>u</Utente><token>T</token><ElencoSchedine><string>{}</string></ElencoSchedine>",
            rows[0]
        ),
    )
    .await;
}

#[tokio::test]
async fn apartment_operations_put_the_id_last() {
    // L'ID 0 è valido: non equivale ad "assente".
    for (operation, id) in [
        ("GestioneAppartamenti_Test", 0),
        ("GestioneAppartamenti_Send", 4),
    ] {
        let server = serve(operation, xml(200, &one_valid_row(operation))).await;
        let client = client(&server);
        let rows = records(&["16ROSSI"]);
        let outcome = if operation.ends_with("_Send") {
            client.send("u", "T", &rows, Some(id)).await
        } else {
            client.test("u", "T", &rows, Some(id)).await
        };
        assert_eq!(outcome.unwrap().rows.len(), 1);
        assert_sent(
            &server,
            operation,
            &format!(
                "<Utente>u</Utente><token>T</token><ElencoSchedine><string>{}</string></ElencoSchedine>\
                 <IdAppartamento>{id}</IdAppartamento>",
                rows[0]
            ),
        )
        .await;
    }
}

#[tokio::test]
async fn batch_with_invalid_token_has_no_result_node() {
    for (operation, apartment) in [
        ("Test", None),
        ("Send", None),
        ("GestioneAppartamenti_Test", Some(1)),
        ("GestioneAppartamenti_Send", Some(1)),
    ] {
        let body = reply(
            operation,
            &format!("<{operation}Result>{BAD_TOKEN}</{operation}Result>"),
        );
        let server = serve(operation, xml(200, &body)).await;
        let client = client(&server);
        let rows = records(&["16ROSSI"]);
        let result = if operation.ends_with("Send") {
            client.send("u", "x", &rows, apartment).await
        } else {
            client.test("u", "x", &rows, apartment).await
        };
        assert_eq!(service_error(result).kind(), ErrorKind::TokenInvalid);
        assert_eq!(request_count(&server).await, 1);
    }
}

#[tokio::test]
async fn row_count_mismatch_is_malformed() {
    let server = serve("Send", xml(200, &one_valid_row("Send"))).await;
    let result = client(&server)
        .send("u", "T", &records(&["17A", "19B"]), None)
        .await;
    assert!(matches!(result, Err(ApiError::Malformed(_))), "{result:?}");
    assert_eq!(request_count(&server).await, 1);
}

#[tokio::test]
async fn batch_size_is_checked_locally() {
    let server = serve("Send", xml(200, &one_valid_row("Send"))).await;
    let client = client(&server);
    let too_many = vec![" ".repeat(168); 1001];
    for rows in [&too_many[..], &[]] {
        for result in [
            client.send("u", "T", rows, None).await,
            client.test("u", "T", rows, None).await,
        ] {
            assert!(
                matches!(result, Err(ApiError::InvalidRequest(_))),
                "{result:?}"
            );
        }
    }
    assert_eq!(request_count(&server).await, 0);
}

#[tokio::test]
async fn the_largest_batch_is_accepted() {
    let row = format!("<EsitoOperazioneServizio>{OK}</EsitoOperazioneServizio>");
    let body = reply(
        "Send",
        &format!(
            "<SendResult>{OK}</SendResult><result><SchedineValide>{MAX_RECORDS}</SchedineValide>\
             <Dettaglio>{}</Dettaglio></result>",
            row.repeat(MAX_RECORDS)
        ),
    );
    let server = serve("Send", xml(200, &body)).await;
    let rows = vec![" ".repeat(168); MAX_RECORDS];
    let outcome = client(&server).send("u", "T", &rows, None).await.unwrap();
    assert_eq!(outcome.valid_count, 1000);
    assert_eq!(outcome.rows.len(), 1000);
}

#[tokio::test]
async fn success_without_row_details_is_malformed() {
    for result in [
        "",
        "<result><SchedineValide>1</SchedineValide></result>",
        "<result><SchedineValide>1</SchedineValide><Dettaglio>\
         <EsitoOperazioneServizio xsi:nil=\"true\"/></Dettaglio></result>",
    ] {
        let body = reply("Send", &format!("<SendResult>{OK}</SendResult>{result}"));
        let server = serve("Send", xml(200, &body)).await;
        let outcome = client(&server)
            .send("u", "T", &records(&["16ROSSI"]), None)
            .await;
        assert!(
            matches!(outcome, Err(ApiError::Malformed(_))),
            "{outcome:?}"
        );
        assert_eq!(request_count(&server).await, 1);
    }
}

// --- Appartamenti ----------------------------------------------------------

#[tokio::test]
async fn add_apartment_sends_fields_in_wsdl_order() {
    const OP: &str = "GestioneAppartamenti_AggiungiAppartamento";
    let server = serve(
        OP,
        xml(200, &reply(OP, &format!("<{OP}Result>{OK}</{OP}Result>"))),
    )
    .await;
    let apartment = NewApartment {
        description: "Casa A & B".into(),
        comune_code: "415063049".into(),
        address: "Via X 8".into(),
        owner: "Nome".into(),
    };
    client(&server)
        .add_apartment("u", "T", &apartment)
        .await
        .unwrap();
    assert_sent(
        &server,
        OP,
        "<Utente>u</Utente><token>T</token><Descrizione>Casa A &amp; B</Descrizione>\
         <ComuneCodice>415063049</ComuneCodice><Indirizzo>Via X 8</Indirizzo>\
         <Proprietario>Nome</Proprietario>",
    )
    .await;
}

#[tokio::test]
async fn disable_apartment_success() {
    const OP: &str = "GestioneAppartamenti_DisabilitaAppartamento";
    let server = serve(
        OP,
        xml(200, &reply(OP, &format!("<{OP}Result>{OK}</{OP}Result>"))),
    )
    .await;
    client(&server)
        .disable_apartment("u", "T", 7)
        .await
        .unwrap();
    assert_sent(
        &server,
        OP,
        "<Utente>u</Utente><token>T</token><IdAppartamento>7</IdAppartamento>",
    )
    .await;
}

#[tokio::test]
async fn apartment_changes_refused_by_the_service() {
    let refused = "<esito>false</esito><ErroreCod>40</ErroreCod>\
        <ErroreDes>APPARTAMENTO_CAMPO_NON_CORRETTO</ErroreDes><ErroreDettaglio/>";
    const ADD: &str = "GestioneAppartamenti_AggiungiAppartamento";
    const DISABLE: &str = "GestioneAppartamenti_DisabilitaAppartamento";
    let answer = |op| {
        xml(
            200,
            &reply(op, &format!("<{op}Result>{refused}</{op}Result>")),
        )
    };

    let server = serve(ADD, answer(ADD)).await;
    let apartment = NewApartment {
        description: String::new(),
        comune_code: String::new(),
        address: String::new(),
        owner: String::new(),
    };
    let result = client(&server).add_apartment("u", "T", &apartment).await;
    assert_eq!(service_error(result).code, Some(40));

    let server = serve(DISABLE, answer(DISABLE)).await;
    let result = client(&server).disable_apartment("u", "T", 7).await;
    assert_eq!(service_error(result).code, Some(40));
}

// --- Tabella ---------------------------------------------------------------

#[tokio::test]
async fn table_returns_the_csv() {
    let body = reply(
        "Tabella",
        &format!(
            "<TabellaResult>{OK}</TabellaResult><CSV>IDAPP;Descrizione;COMUNE;PROV;Indirizzo;Proprietario\n\
             0;VILLA &amp; MARE;LIGNANO-SABBIADORO;UD;VIA CEN N. 5;COGNOME PAOLO</CSV>"
        ),
    );
    let server = serve("Tabella", xml(200, &body)).await;
    let csv = client(&server)
        .table("u", "T", TableKind::Apartments)
        .await
        .unwrap();
    assert_eq!(
        csv,
        "IDAPP;Descrizione;COMUNE;PROV;Indirizzo;Proprietario\n\
         0;VILLA & MARE;LIGNANO-SABBIADORO;UD;VIA CEN N. 5;COGNOME PAOLO"
    );
    assert_sent(
        &server,
        "Tabella",
        "<Utente>u</Utente><token>T</token><tipo>ListaAppartamenti</tipo>",
    )
    .await;
}

#[tokio::test]
async fn table_with_invalid_token() {
    let body = reply(
        "Tabella",
        &format!("<TabellaResult>{BAD_TOKEN}</TabellaResult><CSV/>"),
    );
    let server = serve("Tabella", xml(200, &body)).await;
    let result = client(&server).table("u", "x", TableKind::Places).await;
    assert_eq!(service_error(result).kind(), ErrorKind::TokenInvalid);
}

#[tokio::test]
async fn table_sends_the_wsdl_name_of_every_kind() {
    let body = reply(
        "Tabella",
        &format!("<TabellaResult>{OK}</TabellaResult><CSV>x</CSV>"),
    );
    for (kind, name) in [
        (TableKind::Places, "Luoghi"),
        (TableKind::DocumentTypes, "Tipi_Documento"),
        (TableKind::GuestTypes, "Tipi_Alloggiato"),
        (TableKind::ErrorTypes, "TipoErrore"),
        (TableKind::Apartments, "ListaAppartamenti"),
    ] {
        let server = serve("Tabella", xml(200, &body)).await;
        client(&server).table("u", "T", kind).await.unwrap();
        assert_sent(
            &server,
            "Tabella",
            &format!("<Utente>u</Utente><token>T</token><tipo>{name}</tipo>"),
        )
        .await;
    }
}

// --- Ricevuta --------------------------------------------------------------

fn receipt_reply(pdf: &str) -> ResponseTemplate {
    xml(
        200,
        &reply(
            "Ricevuta",
            &format!("<RicevutaResult>{OK}</RicevutaResult>{pdf}"),
        ),
    )
}

#[tokio::test]
async fn receipt_decodes_wrapped_base64() {
    // "%PDF-1.4\nricevuta di prova\n%%EOF" spezzato su più righe.
    let server = serve(
        "Ricevuta",
        receipt_reply("<PDF>JVBERi0xLjQKcmlj\r\n  ZXZ1dGEgZGkg&#xD;\ncHJvdmEKJSVFT0Y=\n</PDF>"),
    )
    .await;
    let pdf = client(&server)
        .receipt("u", "T", date(2026, 12, 8))
        .await
        .unwrap();
    assert_eq!(pdf, b"%PDF-1.4\nricevuta di prova\n%%EOF");
    assert_sent(
        &server,
        "Ricevuta",
        "<Utente>u</Utente><token>T</token><Data>2026-12-08T00:00:00</Data>",
    )
    .await;
}

#[tokio::test]
async fn receipt_without_pdf() {
    for pdf in ["", "<PDF/>", "<PDF>\n </PDF>", "<PDF xsi:nil=\"true\"/>"] {
        let server = serve("Ricevuta", receipt_reply(pdf)).await;
        let result = client(&server).receipt("u", "T", date(2026, 12, 8)).await;
        assert_eq!(result, Err(ApiError::EmptyReceipt), "{pdf:?}");
        assert_eq!(request_count(&server).await, 1);
    }
}

#[tokio::test]
async fn receipt_that_is_not_a_pdf() {
    // "Nessun invio" in base64, e un testo che base64 non è.
    for pdf in ["<PDF>TmVzc3VuIGludmlv</PDF>", "<PDF>non-base64!</PDF>"] {
        let server = serve("Ricevuta", receipt_reply(pdf)).await;
        let result = client(&server).receipt("u", "T", date(2026, 12, 8)).await;
        assert!(matches!(result, Err(ApiError::Malformed(_))), "{result:?}");
    }
}

#[tokio::test]
async fn receipt_refused_without_pdf_node() {
    let body = reply(
        "Ricevuta",
        "<RicevutaResult><esito>false</esito><ErroreCod>51</ErroreCod>\
         <ErroreDes>ERRORE_RECUPERO_RICEVUTA</ErroreDes></RicevutaResult>",
    );
    let server = serve("Ricevuta", xml(200, &body)).await;
    let result = client(&server).receipt("u", "T", date(2026, 12, 8)).await;
    assert_eq!(service_error(result).kind(), ErrorKind::Receipt);
}

// --- Trasporto, Fault e tentativi -------------------------------------------

#[tokio::test]
async fn soap_fault_is_not_retried() {
    let fault = envelope(
        "<soap:Fault><faultcode>soap:Server</faultcode>\
         <faultstring>Server was unable to process request.</faultstring><detail/></soap:Fault>",
    );
    for status in [500, 200] {
        let server = serve("Tabella", xml(status, &fault)).await;
        let result = client(&server).table("u", "T", TableKind::ErrorTypes).await;
        assert_eq!(
            result,
            Err(ApiError::Fault(
                "Server was unable to process request.".into()
            ))
        );
        assert_eq!(request_count(&server).await, 1);
    }
}

#[tokio::test]
async fn send_timeout_is_never_retried() {
    let slow = xml(200, &one_valid_row("Send")).set_delay(Duration::from_secs(5));
    let server = serve("Send", slow).await;
    let result = impatient_client(&server)
        .send("u", "T", &records(&["16ROSSI"]), None)
        .await;
    assert_eq!(result, Err(ApiError::Timeout));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(request_count(&server).await, 1);
}

#[tokio::test]
async fn idempotent_timeout_is_retried_until_exhausted() {
    let slow = xml(200, &one_valid_row("Test")).set_delay(Duration::from_secs(5));
    let server = serve("Test", slow).await;
    let result = impatient_client(&server)
        .test("u", "T", &records(&["16ROSSI"]), None)
        .await;
    assert_eq!(result, Err(ApiError::Timeout));
    assert_eq!(request_count(&server).await, 1 + RETRIES as usize);
}

#[tokio::test]
async fn idempotent_call_recovers_after_a_5xx() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503).set_body_string("<html>manutenzione"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(receipt_reply("<PDF>JVBERi0xLjQ=</PDF>"))
        .mount(&server)
        .await;
    let pdf = client(&server).receipt("u", "T", date(2026, 12, 8)).await;
    assert_eq!(pdf.unwrap(), b"%PDF-1.4");
    assert_eq!(request_count(&server).await, 2);
}

#[tokio::test]
async fn persistent_5xx_is_reported_after_the_last_retry() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let result = client(&server).generate_token("u", "p", "k").await;
    assert_eq!(result, Err(ApiError::Http(503)));
    assert_eq!(request_count(&server).await, 1 + RETRIES as usize);
}

#[tokio::test]
async fn non_idempotent_calls_are_not_retried_on_5xx() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(502))
        .mount(&server)
        .await;
    let client = client(&server);
    let apartment = NewApartment {
        description: "A".into(),
        comune_code: "415063049".into(),
        address: "B".into(),
        owner: "C".into(),
    };
    let rows = records(&["16ROSSI"]);
    let refused = ApiError::Http(502);
    assert_eq!(
        client.send("u", "T", &rows, None).await.unwrap_err(),
        refused
    );
    assert_eq!(
        client.send("u", "T", &rows, Some(1)).await.unwrap_err(),
        refused
    );
    assert_eq!(
        client
            .add_apartment("u", "T", &apartment)
            .await
            .unwrap_err(),
        refused
    );
    assert_eq!(
        client.disable_apartment("u", "T", 1).await.unwrap_err(),
        refused
    );
    assert_eq!(request_count(&server).await, 4);
}

#[tokio::test]
async fn client_errors_and_redirects_are_final() {
    for status in [404, 307] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(status).insert_header("Location", "/altrove"))
            .mount(&server)
            .await;
        let result = client(&server).authentication_test("u", "T").await;
        assert_eq!(result, Err(ApiError::Http(status)));
        assert_eq!(request_count(&server).await, 1);
    }
}

/// Server che legge la richiesta e chiude la connessione senza rispondere.
async fn hang_up_server() -> (String, Arc<AtomicUsize>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            seen.fetch_add(1, Ordering::SeqCst);
            let _ = std::io::Read::read(&mut stream.unwrap(), &mut [0; 8192]);
        }
    });
    (url, count)
}

#[tokio::test]
async fn dropped_connection_is_retried_only_when_idempotent() {
    let (url, count) = hang_up_server().await;
    let client = Client::with_config(config(url)).unwrap();

    let result = client.send("u", "T", &records(&["16ROSSI"]), None).await;
    assert!(matches!(result, Err(ApiError::Network(_))), "{result:?}");
    assert_eq!(count.load(Ordering::SeqCst), 1);

    let result = client.authentication_test("u", "T").await;
    assert!(matches!(result, Err(ApiError::Network(_))), "{result:?}");
    assert_eq!(count.load(Ordering::SeqCst), 2 + RETRIES as usize);
}

#[tokio::test]
async fn unexpected_bodies_are_malformed() {
    let other_operation = reply("Send", &format!("<SendResult>{OK}</SendResult>"));
    for body in [
        "",
        "<html><body>Avviso</body></html>",
        other_operation.as_str(),
    ] {
        let server = serve("Authentication_Test", xml(200, body)).await;
        let result = client(&server).authentication_test("u", "T").await;
        assert!(
            matches!(result, Err(ApiError::Malformed(_))),
            "{body}: {result:?}"
        );
    }
}

#[test]
fn rejects_an_invalid_endpoint() {
    assert!(matches!(
        Client::with_endpoint("non un url"),
        Err(ApiError::InvalidRequest(_))
    ));
    assert!(Client::new().is_ok());
}

#[test]
fn credentials_never_travel_in_clear_text() {
    for url in [
        "http://alloggiati.example/service.asmx",
        "http://127.0.0.1.example/",
        "http://192.168.1.10/",
        "ftp://localhost/",
        "mailto:a@example.com",
    ] {
        assert!(
            matches!(Client::with_endpoint(url), Err(ApiError::InvalidRequest(_))),
            "accettato: {url}"
        );
    }
    for url in [
        "https://alloggiati.example/service.asmx",
        "http://localhost:8080/",
        "http://127.0.0.1:8080/",
        "http://[::1]:8080/",
    ] {
        assert!(Client::with_endpoint(url).is_ok(), "rifiutato: {url}");
    }
}

#[test]
fn defaults_follow_the_design() {
    let config = ClientConfig::default();
    assert_eq!(config.endpoint, DEFAULT_ENDPOINT);
    assert_eq!(
        DEFAULT_ENDPOINT,
        "https://alloggiatiweb.poliziadistato.it/service/service.asmx"
    );
    assert_eq!(config.timeout, Duration::from_secs(60));
    assert_eq!(config.max_retries, 3);
}

/// I comandi Tauri e `tokio::spawn` richiedono future `Send`.
#[test]
fn client_and_futures_can_cross_threads() {
    fn assert_send<T: Send>(_: &T) {}
    fn assert_shared<T: Send + Sync + 'static>(_: &T) {}
    let client = Client::new().unwrap();
    assert_shared(&client);
    assert_send(&client.generate_token("u", "p", "k"));
    assert_send(&client.send("u", "T", &[], None));
    assert_send(&client.receipt("u", "T", date(2026, 12, 8)));
}
