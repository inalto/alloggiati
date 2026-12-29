//! Estrazione con un modello visivo servito da Ollama sulla macchina dell'utente.

use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use jiff::civil::Date;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

use crate::fiscal_code;
use crate::types::{Confidence, DocKind, ScannedDocument, SexGuess, Source};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Su CPU un'immagine può richiedere minuti.
const CHAT_TIMEOUT: Duration = Duration::from_secs(300);

const PROMPT: &str = "Read this photo of an identity document and return a JSON object with these keys: \
document_type (one of \"italian_eid\", \"passport\", \"id_card\", \"driving_licence\", \"unknown\"), \
surname, given_names, sex (\"M\" or \"F\"), birth_date (YYYY-MM-DD), \
nationality (ISO 3166 alpha-3), issuing_state (ISO 3166 alpha-3), document_number, \
expiry_date (YYYY-MM-DD), fiscal_code (Italian codice fiscale, 16 characters), \
birth_place (municipality or country as printed), \
issue_place (municipality or authority that issued the document, as printed). \
Copy the text exactly as printed. Use null for anything not visible: never guess.";

const KEYS: [&str; 12] = [
    "document_type",
    "surname",
    "given_names",
    "sex",
    "birth_date",
    "nationality",
    "issuing_state",
    "document_number",
    "expiry_date",
    "fiscal_code",
    "birth_place",
    "issue_place",
];

/// Server Ollama e modello da usare. L'immagine viene inviata solo a `base_url`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OllamaVlm {
    /// Per esempio `http://localhost:11434`.
    pub base_url: String,
    /// Per esempio `qwen3.5:2b`.
    pub model: String,
}

#[derive(Debug, Error)]
pub enum VlmError {
    #[error("server Ollama non raggiungibile")]
    Unreachable,
    #[error("il modello non ha risposto in tempo")]
    Timeout,
    #[error("il modello non è installato in Ollama")]
    ModelMissing,
    /// Ollama inoltrerebbe la foto a un servizio esterno.
    #[error("i modelli cloud di Ollama inviano la foto a un servizio esterno: scegline uno locale")]
    CloudModel,
    #[error("Ollama ha risposto con un errore ({status}): {message}")]
    Server { status: u16, message: String },
    #[error("risposta del modello non comprensibile")]
    Malformed,
}

/// Risposta grezza del modello; i valori vuoti sono `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VlmExtraction {
    #[serde(deserialize_with = "text")]
    pub document_type: Option<String>,
    #[serde(deserialize_with = "text")]
    pub surname: Option<String>,
    #[serde(deserialize_with = "text")]
    pub given_names: Option<String>,
    #[serde(deserialize_with = "text")]
    pub sex: Option<String>,
    #[serde(deserialize_with = "text")]
    pub birth_date: Option<String>,
    #[serde(deserialize_with = "text")]
    pub nationality: Option<String>,
    #[serde(deserialize_with = "text")]
    pub issuing_state: Option<String>,
    #[serde(deserialize_with = "text")]
    pub document_number: Option<String>,
    #[serde(deserialize_with = "text")]
    pub expiry_date: Option<String>,
    #[serde(deserialize_with = "text")]
    pub fiscal_code: Option<String>,
    #[serde(deserialize_with = "text")]
    pub birth_place: Option<String>,
    #[serde(deserialize_with = "text")]
    pub issue_place: Option<String>,
}

/// I modelli piccoli usano spesso stringhe segnaposto o numeri al posto di `null` e testo.
fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let value = match Value::deserialize(deserializer)? {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return Ok(None),
    };
    let placeholder = ["", "null", "none", "n/a", "unknown", "-"]
        .iter()
        .any(|p| value.eq_ignore_ascii_case(p));
    Ok((!placeholder).then_some(value))
}

#[derive(Deserialize)]
struct ChatResponse {
    message: ChatMessage,
}

#[derive(Deserialize)]
struct ChatMessage {
    content: String,
}

#[derive(Deserialize)]
struct TagsResponse {
    #[serde(default)]
    models: Vec<ModelTag>,
}

#[derive(Deserialize)]
struct ModelTag {
    name: String,
    /// Presenti solo per i modelli eseguiti altrove, anche se rinominati.
    #[serde(default)]
    remote_host: Option<String>,
    #[serde(default)]
    remote_model: Option<String>,
}

/// Vero se il nome indica un modello cloud di Ollama (`nome:cloud`, `nome:120b-cloud`):
/// il server locale ne inoltra le richieste a un servizio esterno.
#[must_use]
pub fn is_cloud_model(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    name.ends_with(":cloud") || name.ends_with("-cloud")
}

impl OllamaVlm {
    pub fn new(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            model: model.into(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url.trim_end_matches('/'))
    }

    fn client(&self) -> Result<reqwest::Client, VlmError> {
        alloggiati_http::client_builder()
            .connect_timeout(CONNECT_TIMEOUT)
            // La foto non deve poter essere dirottata verso un altro host né passare da un
            // proxy configurato nell'ambiente.
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| VlmError::Unreachable)
    }

    /// Verifica, senza inviare immagini, che il server risponda e che il modello sia
    /// installato ed eseguito lì.
    pub async fn check(&self) -> Result<(), VlmError> {
        if is_cloud_model(&self.model) {
            return Err(VlmError::CloudModel);
        }
        let response = self
            .client()?
            .get(self.url("/api/tags"))
            .timeout(CONNECT_TIMEOUT)
            .send()
            .await
            .map_err(network_error)?;
        if !response.status().is_success() {
            return Err(VlmError::Unreachable);
        }
        let body = response.bytes().await.map_err(network_error)?;
        let tags: TagsResponse = serde_json::from_slice(&body).map_err(|_| VlmError::Malformed)?;
        let latest = format!("{}:latest", self.model);
        let model = tags
            .models
            .iter()
            .find(|m| m.name == self.model)
            .or_else(|| tags.models.iter().find(|m| m.name == latest))
            .ok_or(VlmError::ModelMissing)?;
        let remote = |field: &Option<String>| field.as_ref().is_some_and(|v| !v.is_empty());
        if remote(&model.remote_host) || remote(&model.remote_model) {
            return Err(VlmError::CloudModel);
        }
        Ok(())
    }

    /// Vero se il server risponde e il modello è installato ed eseguito lì.
    pub async fn is_available(&self) -> bool {
        self.check().await.is_ok()
    }

    /// Chiede al modello i dati visibili nell'immagine, che parte solo se
    /// [`OllamaVlm::check`] conferma un modello locale.
    pub async fn extract(&self, image: &[u8]) -> Result<VlmExtraction, VlmError> {
        self.check().await?;
        let properties: serde_json::Map<String, Value> = KEYS
            .iter()
            .map(|k| ((*k).to_string(), json!({ "type": ["string", "null"] })))
            .collect();
        let body = json!({
            "model": self.model,
            "stream": false,
            "think": false,
            "format": { "type": "object", "properties": properties, "required": KEYS },
            "options": { "temperature": 0 },
            "messages": [{
                "role": "user",
                "content": PROMPT,
                "images": [STANDARD.encode(image)],
            }],
        });
        let response = self
            .client()?
            .post(self.url("/api/chat"))
            .timeout(CHAT_TIMEOUT)
            .header("content-type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .map_err(network_error)?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(network_error)?;
        if !status.is_success() {
            let message = serde_json::from_slice::<Value>(&bytes)
                .ok()
                .and_then(|v| v.get("error")?.as_str().map(str::to_string))
                .unwrap_or_else(|| "nessun dettaglio".to_string());
            return Err(VlmError::Server {
                status: status.as_u16(),
                message,
            });
        }
        let chat: ChatResponse = serde_json::from_slice(&bytes).map_err(|_| VlmError::Malformed)?;
        parse_content(&chat.message.content).ok_or(VlmError::Malformed)
    }
}

fn network_error(error: reqwest::Error) -> VlmError {
    if error.is_timeout() && !error.is_connect() {
        VlmError::Timeout
    } else {
        VlmError::Unreachable
    }
}

/// Accetta anche JSON circondato da testo o da un blocco Markdown.
fn parse_content(content: &str) -> Option<VlmExtraction> {
    let start = content.find('{')?;
    let end = content.rfind('}')?;
    serde_json::from_str(content.get(start..=end)?).ok()
}

fn parse_date(value: &str) -> Option<Date> {
    let parts: Vec<i16> = value
        .split(['-', '/', '.'])
        .map(|p| p.trim().parse().ok())
        .collect::<Option<_>>()?;
    let (year, month, day) = match parts.as_slice() {
        [y, m, d] if *y > 999 => (*y, *m, *d),
        [d, m, y] if *y > 999 => (*y, *m, *d),
        _ => return None,
    };
    Date::new(year, i8::try_from(month).ok()?, i8::try_from(day).ok()?).ok()
}

fn state_code(value: String) -> Option<String> {
    let code = value.to_uppercase();
    (code == "D" || (code.len() == 3 && code.bytes().all(|c| c.is_ascii_uppercase())))
        .then_some(code)
}

impl VlmExtraction {
    /// Riempie i campi vuoti di `doc`, sempre con confidenza `Guess`.
    pub(crate) fn fill(self, doc: &mut ScannedDocument, today: Date) {
        let (guess, vlm) = (Confidence::Guess, Source::Vlm);
        let upper = |v: Option<String>| v.map(|s| s.to_uppercase());
        let (before, kind_before) = (doc.filled(), doc.kind);
        if matches!(doc.kind, None | Some(DocKind::Unknown)) {
            let kind = match self.document_type.as_deref() {
                Some("italian_eid") => Some(DocKind::ItalianEId),
                Some("passport") => Some(DocKind::Passport),
                Some("id_card") => Some(DocKind::IdCard),
                Some("driving_licence") => Some(DocKind::DrivingLicence),
                _ => None,
            };
            doc.kind = kind.or(doc.kind);
        }
        doc.surname.fill(upper(self.surname), guess, vlm);
        doc.given_names.fill(upper(self.given_names), guess, vlm);
        let sex = self.sex.and_then(|s| match s.to_uppercase().as_str() {
            "M" => Some(SexGuess::Male),
            "F" => Some(SexGuess::Female),
            _ => None,
        });
        doc.sex.fill(sex, guess, vlm);
        let birth = self.birth_date.as_deref().and_then(parse_date);
        doc.birth_date
            .fill(birth.filter(|d| *d <= today), guess, vlm);
        doc.nationality_iso3
            .fill(self.nationality.and_then(state_code), guess, vlm);
        doc.issuing_state_iso3
            .fill(self.issuing_state.and_then(state_code), guess, vlm);
        let number = upper(self.document_number)
            .map(|n| n.split_whitespace().collect::<String>())
            .filter(|n| !n.is_empty());
        doc.document_number.fill(number, guess, vlm);
        doc.expiry
            .fill(self.expiry_date.as_deref().and_then(parse_date), guess, vlm);
        // Un codice fiscale inventato quasi mai supera il carattere di controllo.
        let cf = self
            .fiscal_code
            .and_then(|c| fiscal_code::parse_at(&c, today).ok());
        let plausible = |cf: &fiscal_code::FiscalCode| {
            doc.birth_date.confidence == Confidence::Guess
                || doc
                    .birth_date
                    .value
                    .is_none_or(|d| cf.matches_birth_date(d))
        };
        if let Some(cf) = cf.filter(|cf| doc.fiscal_code.is_empty() && plausible(cf)) {
            doc.birth_place_belfiore.fill(Some(cf.belfiore), guess, vlm);
            doc.fiscal_code.fill(Some(cf.code), guess, vlm);
        }
        doc.birth_place_text
            .fill(upper(self.birth_place), guess, vlm);
        doc.issue_place_text
            .fill(upper(self.issue_place), guess, vlm);
        if doc.filled() > before || doc.kind != kind_before {
            doc.warnings.push(
                "Alcuni campi sono stati letti da un modello di intelligenza artificiale: controllali."
                    .to_string(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract_from_text;
    use crate::{Field, OcrEngine, OcrError, scan};
    use jiff::civil::date;
    use wiremock::matchers::{body_partial_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const TODAY: Date = date(2026, 12, 29);
    const MRZ: &str = "C<ITACA00000AA4<<<<<<<<<<<<<<<\n6412308F2212304ITA<<<<<<<<<<<0\nROSSI<<BIANCA<<<<<<<<<<<<<<<<<";

    struct FixedOcr;

    #[async_trait::async_trait]
    impl OcrEngine for FixedOcr {
        async fn recognize(&self, _: &[u8]) -> Result<String, OcrError> {
            Ok(MRZ.to_string())
        }
        fn name(&self) -> &'static str {
            "fixed"
        }
    }

    fn chat(content: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({
            "model": "m", "done": true,
            "message": { "role": "assistant", "content": content },
        }))
    }

    async fn tags(server: &MockServer, models: Value) {
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"models": models})))
            .mount(server)
            .await;
    }

    async fn server(response: ResponseTemplate) -> (MockServer, OllamaVlm) {
        let server = MockServer::start().await;
        tags(&server, json!([{"name": "m"}])).await;
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .and(body_partial_json(json!({
                "model": "m", "stream": false,
                "format": { "type": "object" },
                "messages": [{ "role": "user" }],
            })))
            .respond_with(response)
            .mount(&server)
            .await;
        let vlm = OllamaVlm::new(format!("{}/", server.uri()), "m");
        (server, vlm)
    }

    #[tokio::test]
    async fn sends_image_and_parses_json() {
        let (server, vlm) = server(chat(
            "```json\n{\"surname\":\"Rossi\",\"sex\":\"null\",\"birth_place\":\" Roma \",\"document_number\":123,\"extra\":[]}\n```",
        ))
        .await;
        let got = vlm.extract(b"foto").await.unwrap();
        assert_eq!(got.surname.as_deref(), Some("Rossi"));
        assert_eq!(got.sex, None);
        assert_eq!(got.birth_place.as_deref(), Some("Roma"));
        assert_eq!(got.document_number.as_deref(), Some("123"));
        let request = &server.received_requests().await.unwrap()[1];
        let body: Value = serde_json::from_slice(&request.body).unwrap();
        assert_eq!(body["messages"][0]["images"][0], STANDARD.encode(b"foto"));
    }

    #[tokio::test]
    async fn errors_are_classified() {
        let (_server, vlm) =
            server(ResponseTemplate::new(404).set_body_json(json!({"error": "model not found"})))
                .await;
        assert!(matches!(
            vlm.extract(b"x").await,
            Err(VlmError::Server { status: 404, message }) if message == "model not found"
        ));
        let (_server, vlm) = self::server(chat("non lo so")).await;
        assert!(matches!(vlm.extract(b"x").await, Err(VlmError::Malformed)));
        let vlm = OllamaVlm::new("http://127.0.0.1:1", "m");
        assert!(matches!(
            vlm.extract(b"x").await,
            Err(VlmError::Unreachable)
        ));
        assert!(!vlm.is_available().await);
    }

    #[tokio::test]
    async fn availability_requires_the_model() {
        let server = MockServer::start().await;
        tags(
            &server,
            json!([{"name": "qwen3.5:2b"}, {"name": "altro:latest"}]),
        )
        .await;
        for (model, expected) in [("qwen3.5:2b", true), ("altro", true), ("qwen3.5", false)] {
            assert_eq!(
                OllamaVlm::new(server.uri(), model).is_available().await,
                expected
            );
        }
    }

    /// Il server riceve al più la richiesta dell'elenco, mai la foto.
    #[tokio::test]
    async fn photos_never_reach_cloud_models() {
        let server = MockServer::start().await;
        tags(
            &server,
            json!([
                {"name": "vl:cloud"},
                {"name": "copia:latest", "remote_model": "vl", "remote_host": "https://example.com"},
            ]),
        )
        .await;
        for model in ["vl:cloud", " VL:120b-Cloud ", "copia"] {
            let vlm = OllamaVlm::new(server.uri(), model);
            assert!(matches!(
                vlm.extract(b"foto").await,
                Err(VlmError::CloudModel)
            ));
            assert!(!vlm.is_available().await);
        }
        let vlm = OllamaVlm::new(server.uri(), "assente");
        assert!(matches!(
            vlm.extract(b"foto").await,
            Err(VlmError::ModelMissing)
        ));
        let requests = server.received_requests().await.unwrap();
        assert!(requests.iter().all(|r| r.url.path() == "/api/tags"));
        assert!(!is_cloud_model("qwen3.5:2b") && !is_cloud_model("cloudy:latest"));
    }

    #[test]
    fn fills_only_empty_fields_as_guesses() {
        let mut doc = extract_from_text(MRZ, TODAY);
        let verified = doc.clone();
        VlmExtraction {
            document_type: Some("passport".into()),
            surname: Some("Verdi".into()),
            document_number: Some("ZZ99999ZZ".into()),
            birth_date: Some("1999-01-01".into()),
            birth_place: Some("Roma".into()),
            fiscal_code: Some("RSSMRA80A01H501X".into()),
            ..VlmExtraction::default()
        }
        .fill(&mut doc, TODAY);
        assert_eq!(doc.kind, verified.kind);
        assert_eq!(doc.surname, verified.surname);
        assert_eq!(doc.document_number, verified.document_number);
        assert_eq!(doc.birth_date, verified.birth_date);
        assert_eq!(
            doc.birth_place_text,
            Field::new("ROMA".into(), Confidence::Guess, Source::Vlm)
        );
        // Carattere di controllo errato: scartato.
        assert!(doc.fiscal_code.is_empty());
    }

    #[test]
    fn fiscal_code_must_agree_with_a_reliable_birth_date() {
        let extraction = || VlmExtraction {
            document_type: Some("passport".into()),
            fiscal_code: Some("RSSMRA80A01H501U".into()),
            ..VlmExtraction::default()
        };
        let mut doc = extract_from_text(MRZ, TODAY);
        extraction().fill(&mut doc, TODAY);
        assert!(doc.fiscal_code.is_empty() && doc.birth_place_belfiore.is_empty());
        let mut doc = ScannedDocument::default();
        extraction().fill(&mut doc, TODAY);
        assert_eq!(
            doc.birth_place_belfiore,
            Field::new("H501".into(), Confidence::Guess, Source::Vlm)
        );
        // Anche il solo tipo di documento dedotto dal modello va segnalato.
        let mut doc = ScannedDocument::default();
        VlmExtraction {
            document_type: Some("passport".into()),
            ..VlmExtraction::default()
        }
        .fill(&mut doc, TODAY);
        assert_eq!(doc.kind, Some(DocKind::Passport));
        assert_eq!(doc.warnings.len(), 1);
    }

    #[test]
    fn dates_and_states_are_validated() {
        assert_eq!(parse_date("1964-12-30"), Some(date(1964, 12, 30)));
        assert_eq!(parse_date("30/12/1964"), Some(date(1964, 12, 30)));
        assert_eq!(parse_date("1964-13-30"), None);
        assert_eq!(parse_date("64-12-30"), None);
        assert_eq!(state_code("ita".into()).as_deref(), Some("ITA"));
        assert_eq!(state_code("Italia".into()), None);
    }

    #[tokio::test]
    async fn scan_uses_vlm_and_survives_its_failure() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(8, 8)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        let (_server, vlm) = server(chat(r#"{"surname":"VERDI","issue_place":"Tivoli"}"#)).await;
        let doc = scan(&png, &FixedOcr, Some(&vlm), TODAY).await.unwrap();
        assert_eq!(doc.surname.value.as_deref(), Some("ROSSI"));
        assert_eq!(doc.issue_place_text.value.as_deref(), Some("TIVOLI"));

        let vlm = OllamaVlm::new("http://127.0.0.1:1", "m");
        let doc = scan(&png, &FixedOcr, Some(&vlm), TODAY).await.unwrap();
        assert_eq!(doc.surname.value.as_deref(), Some("ROSSI"));
        assert!(doc.warnings.iter().any(|w| w.contains("modello locale")));
    }
}
