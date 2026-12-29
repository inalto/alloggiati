//! Interpretazione delle risposte SOAP.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use jiff::Timestamp;

use crate::error::{ApiError, ServiceError};
use crate::types::{BatchOutcome, RowOutcome, Token};
use crate::xml::{self, Element};

/// Estrae `<Op>Response` dal body, o il Fault se presente.
pub(crate) fn operation_response(xml: &str, operation: &str) -> Result<Element, ApiError> {
    let envelope = xml::parse(xml)?;
    if envelope.name != "Envelope" {
        return Err(ApiError::Malformed("manca l'envelope SOAP".into()));
    }
    let body = envelope.take("Body")?;
    if let Some(fault) = body.child("Fault") {
        return Err(ApiError::Fault(fault_message(fault)));
    }
    body.take(&format!("{operation}Response"))
}

/// Testo del Fault, se il documento ne contiene uno.
pub(crate) fn find_fault(xml: &str) -> Option<String> {
    let envelope = xml::parse(xml).ok()?;
    envelope
        .child("Body")
        .and_then(|body| body.child("Fault"))
        .map(fault_message)
}

fn fault_message(fault: &Element) -> String {
    let soap12 = || fault.child("Reason").and_then(|r| r.child_text("Text"));
    fault
        .child_text("faultstring")
        .or_else(soap12)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or("SOAP Fault senza descrizione")
        .to_owned()
}

/// Legge un `EsitoOperazioneServizio`: il `Result` interno è l'esito dichiarato.
fn outcome(node: &Element) -> Result<Result<(), ServiceError>, ApiError> {
    let esito = node.required("esito")?.text.trim();
    // Forme lessicali di xs:boolean.
    match esito {
        "true" | "1" => Ok(Ok(())),
        "false" | "0" => {
            let text = |name| node.child_text(name).unwrap_or_default().trim().to_owned();
            Ok(Err(ServiceError {
                code: text("ErroreCod").parse().ok(),
                description: text("ErroreDes"),
                detail: text("ErroreDettaglio"),
            }))
        }
        other => Err(ApiError::Malformed(format!(
            "esito non booleano: {other:?}"
        ))),
    }
}

/// Verifica l'esito generale contenuto nel figlio `name`.
pub(crate) fn check(response: &Element, name: &str) -> Result<(), ApiError> {
    outcome(response.required(name)?)?.map_err(ApiError::Service)
}

pub(crate) fn token(response: &Element) -> Result<Token, ApiError> {
    // In GenerateToken l'esito è nel fratello `result`, non in GenerateTokenResult.
    check(response, "result")?;
    let info = response.required("GenerateTokenResult")?;
    let token = info.required("token")?.text.trim();
    if token.is_empty() {
        return Err(ApiError::Malformed("token vuoto".into()));
    }
    Ok(Token {
        token: token.to_owned(),
        issued: timestamp(info, "issued")?,
        expires: timestamp(info, "expires")?,
    })
}

fn timestamp(node: &Element, name: &str) -> Result<Timestamp, ApiError> {
    let text = node.required(name)?.text.trim();
    text.parse()
        .map_err(|_| ApiError::Malformed(format!("data {name} non valida: {text:?}")))
}

pub(crate) fn batch(response: &Element, expected: usize) -> Result<BatchOutcome, ApiError> {
    let result = response.required("result")?;
    let count = result.required("SchedineValide")?.text.trim();
    let valid_count = count
        .parse()
        .map_err(|_| ApiError::Malformed(format!("SchedineValide non valido: {count:?}")))?;
    let rows = result
        .required("Dettaglio")?
        .children
        .iter()
        .filter(|c| c.name == "EsitoOperazioneServizio")
        .map(|row| {
            let error = outcome(row)?.err();
            Ok(RowOutcome {
                ok: error.is_none(),
                error,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    if rows.len() != expected {
        return Err(ApiError::Malformed(format!(
            "ricevuti {} esiti per {expected} schedine",
            rows.len()
        )));
    }
    Ok(BatchOutcome { valid_count, rows })
}

pub(crate) fn receipt(response: &Element) -> Result<Vec<u8>, ApiError> {
    let encoded: String = response
        .child_text("PDF")
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    if encoded.is_empty() {
        return Err(ApiError::EmptyReceipt);
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|e| ApiError::Malformed(format!("PDF non decodificabile da base64 ({e})")))?;
    if !bytes.starts_with(b"%PDF-") {
        return Err(ApiError::Malformed("la ricevuta non è un file PDF".into()));
    }
    Ok(bytes)
}
