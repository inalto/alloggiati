//! Costruzione degli envelope SOAP 1.1.

use quick_xml::escape::partial_escape;

use crate::error::ApiError;

const PROLOGUE: &str = concat!(
    r#"<?xml version="1.0" encoding="utf-8"?>"#,
    r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body>"#,
);
const EPILOGUE: &str = "</soap:Body></soap:Envelope>";

/// Richiesta in costruzione: gli elementi escono nell'ordine di inserimento,
/// che deve essere quello del WSDL.
pub(crate) struct Request {
    operation: &'static str,
    body: String,
}

impl Request {
    pub(crate) fn new(operation: &'static str) -> Self {
        let body = format!(r#"{PROLOGUE}<{operation} xmlns="AlloggiatiService">"#);
        Self { operation, body }
    }

    /// Aggiunge `<name>value</name>`, con escape e senza alcun trim.
    pub(crate) fn field(mut self, name: &str, value: &str) -> Result<Self, ApiError> {
        self.push(name, value)?;
        Ok(self)
    }

    /// Aggiunge un `ArrayOfString`.
    pub(crate) fn strings(mut self, name: &str, values: &[String]) -> Result<Self, ApiError> {
        self.body.push_str(&format!("<{name}>"));
        for value in values {
            self.push("string", value)?;
        }
        self.body.push_str(&format!("</{name}>"));
        Ok(self)
    }

    pub(crate) fn operation(&self) -> &'static str {
        self.operation
    }

    pub(crate) fn finish(mut self) -> String {
        self.body
            .push_str(&format!("</{}>{EPILOGUE}", self.operation));
        self.body
    }

    fn push(&mut self, name: &str, value: &str) -> Result<(), ApiError> {
        // Il valore non va citato nel messaggio: può essere una password.
        if !value.chars().all(is_xml_char) {
            return Err(ApiError::InvalidRequest(format!(
                "il campo {name} contiene caratteri di controllo non ammessi"
            )));
        }
        // Un CR letterale verrebbe normalizzato in LF dal parser del server.
        let escaped = partial_escape(value).replace('\r', "&#13;");
        self.body.push_str(&format!("<{name}>{escaped}</{name}>"));
        Ok(())
    }
}

/// Produzione `Char` di XML 1.0.
fn is_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_documented_envelope() {
        let xml = Request::new("Authentication_Test")
            .field("Utente", "XX000000")
            .and_then(|r| r.field("token", "T"))
            .unwrap()
            .finish();
        assert_eq!(
            xml,
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
             <soap:Envelope xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\"><soap:Body>\
             <Authentication_Test xmlns=\"AlloggiatiService\"><Utente>XX000000</Utente>\
             <token>T</token></Authentication_Test></soap:Body></soap:Envelope>"
        );
    }

    #[test]
    fn escapes_markup_and_keeps_spaces() {
        let xml = Request::new("Test")
            .strings("ElencoSchedine", &["  A&B <C> D'  ".into(), "x\r\n".into()])
            .unwrap()
            .finish();
        assert!(xml.contains(
            "<ElencoSchedine><string>  A&amp;B &lt;C&gt; D'  </string>\
             <string>x&#13;\n</string></ElencoSchedine>"
        ));
    }

    #[test]
    fn rejects_control_characters_without_leaking_the_value() {
        let error = Request::new("GenerateToken")
            .field("Password", "segreta\u{0}")
            .err()
            .unwrap();
        assert!(matches!(&error, ApiError::InvalidRequest(m) if m.contains("Password")));
        assert!(!error.to_string().contains("segreta"));
    }
}
