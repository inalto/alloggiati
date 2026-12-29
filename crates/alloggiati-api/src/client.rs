use std::error::Error as _;
use std::net::IpAddr;
use std::time::Duration;

use jiff::civil::Date;
use reqwest::header::{CONTENT_TYPE, HeaderValue};
use reqwest::{Url, redirect, retry};

use crate::envelope::Request;
use crate::error::ApiError;
use crate::response;
use crate::types::{BatchOutcome, NewApartment, TableKind, Token};
use crate::xml::Element;

/// Endpoint ufficiale del servizio.
pub const DEFAULT_ENDPOINT: &str = "https://alloggiatiweb.poliziadistato.it/service/service.asmx";

/// Numero massimo di schedine per chiamata.
pub const MAX_RECORDS: usize = 1000;

/// Parametri del client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientConfig {
    /// Solo `https`; `http` è ammesso verso il computer stesso, per le prove.
    pub endpoint: String,
    /// Tempo massimo di ogni tentativo, lettura della risposta compresa.
    pub timeout: Duration,
    /// Nuovi tentativi dopo il primo, solo per le operazioni idempotenti.
    pub max_retries: u32,
    /// Attesa prima del primo nuovo tentativo; raddoppia a ogni tentativo.
    pub retry_backoff: Duration,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_ENDPOINT.to_owned(),
            timeout: Duration::from_secs(60),
            max_retries: 3,
            retry_backoff: Duration::from_millis(500),
        }
    }
}

/// Client del web service. Clonarlo costa poco e condivide le connessioni.
#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
    endpoint: Url,
    max_retries: u32,
    retry_backoff: Duration,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Repeat {
    /// Operazione idempotente: si può ritentare.
    Safe,
    /// Una sola richiesta, qualunque cosa accada.
    Never,
}

impl Client {
    /// Client verso l'endpoint ufficiale.
    pub fn new() -> Result<Self, ApiError> {
        Self::with_config(ClientConfig::default())
    }

    /// Client verso un altro endpoint, con i parametri predefiniti.
    pub fn with_endpoint(url: impl Into<String>) -> Result<Self, ApiError> {
        Self::with_config(ClientConfig {
            endpoint: url.into(),
            ..ClientConfig::default()
        })
    }

    /// Client con parametri espliciti.
    pub fn with_config(config: ClientConfig) -> Result<Self, ApiError> {
        let endpoint = Url::parse(&config.endpoint).map_err(|e| {
            ApiError::InvalidRequest(format!("indirizzo del servizio errato ({e})"))
        })?;
        if !is_protected(&endpoint) {
            return Err(ApiError::InvalidRequest(
                "l'indirizzo del servizio deve iniziare con https://".into(),
            ));
        }
        let http = alloggiati_http::client_builder()
            .user_agent(concat!("alloggiati/", env!("CARGO_PKG_VERSION")))
            .timeout(config.timeout)
            // Un 307/308 ripeterebbe il POST, credenziali e schedine comprese.
            .redirect(redirect::Policy::none())
            // I tentativi li decide solo `call`.
            .retry(retry::never())
            .build()
            .map_err(network_error)?;
        Ok(Self {
            http,
            endpoint,
            max_retries: config.max_retries,
            retry_backoff: config.retry_backoff,
        })
    }

    /// `GenerateToken`: ottiene un token di sessione.
    pub async fn generate_token(
        &self,
        user: &str,
        password: &str,
        wskey: &str,
    ) -> Result<Token, ApiError> {
        let request = Request::new("GenerateToken")
            .field("Utente", user)?
            .field("Password", password)?
            .field("WsKey", wskey)?;
        response::token(&self.call(request, Repeat::Safe).await?)
    }

    /// `Authentication_Test`: verifica che il token sia valido.
    pub async fn authentication_test(&self, user: &str, token: &str) -> Result<(), ApiError> {
        let request = authenticated("Authentication_Test", user, token)?;
        let response = self.call(request, Repeat::Safe).await?;
        response::check(&response, "Authentication_TestResult")
    }

    /// `Test`: controlla le schedine senza acquisirle.
    ///
    /// Con `apartment` usa `GestioneAppartamenti_Test`.
    pub async fn test(
        &self,
        user: &str,
        token: &str,
        records: &[String],
        apartment: Option<i32>,
    ) -> Result<BatchOutcome, ApiError> {
        let operation = match apartment {
            Some(_) => "GestioneAppartamenti_Test",
            None => "Test",
        };
        self.batch(operation, user, token, records, apartment, Repeat::Safe)
            .await
    }

    /// `Send`: trasmette le schedine. Non viene mai ritentata.
    ///
    /// Il servizio acquisisce le sole righe corrette: controllare ogni riga
    /// dell'esito. Per gli errori che lasciano l'esito incerto vedi [`ApiError`].
    /// Con `apartment` usa `GestioneAppartamenti_Send`.
    pub async fn send(
        &self,
        user: &str,
        token: &str,
        records: &[String],
        apartment: Option<i32>,
    ) -> Result<BatchOutcome, ApiError> {
        let operation = match apartment {
            Some(_) => "GestioneAppartamenti_Send",
            None => "Send",
        };
        self.batch(operation, user, token, records, apartment, Repeat::Never)
            .await
    }

    /// `Tabella`: scarica una tabella in CSV (separatore `;`, con intestazione).
    pub async fn table(
        &self,
        user: &str,
        token: &str,
        kind: TableKind,
    ) -> Result<String, ApiError> {
        let request = authenticated("Tabella", user, token)?.field("tipo", kind.as_str())?;
        let response = self.call(request, Repeat::Safe).await?;
        response::check(&response, "TabellaResult")?;
        Ok(response.required("CSV")?.text.clone())
    }

    /// `Ricevuta`: scarica il PDF degli invii fatti nella data indicata.
    ///
    /// Esito positivo senza PDF: [`ApiError::EmptyReceipt`].
    pub async fn receipt(&self, user: &str, token: &str, date: Date) -> Result<Vec<u8>, ApiError> {
        // Mezzanotte senza fuso, come nel manuale.
        let request = authenticated("Ricevuta", user, token)?
            .field("Data", &date.at(0, 0, 0, 0).to_string())?;
        let response = self.call(request, Repeat::Safe).await?;
        response::check(&response, "RicevutaResult")?;
        response::receipt(&response)
    }

    /// `GestioneAppartamenti_AggiungiAppartamento`. Non viene mai ritentata.
    ///
    /// Il nuovo ID non viene restituito: va riletto con [`TableKind::Apartments`].
    pub async fn add_apartment(
        &self,
        user: &str,
        token: &str,
        apartment: &NewApartment,
    ) -> Result<(), ApiError> {
        let request = authenticated("GestioneAppartamenti_AggiungiAppartamento", user, token)?
            .field("Descrizione", &apartment.description)?
            .field("ComuneCodice", &apartment.comune_code)?
            .field("Indirizzo", &apartment.address)?
            .field("Proprietario", &apartment.owner)?;
        let response = self.call(request, Repeat::Never).await?;
        response::check(&response, "GestioneAppartamenti_AggiungiAppartamentoResult")
    }

    /// `GestioneAppartamenti_DisabilitaAppartamento`: irreversibile, mai ritentata.
    pub async fn disable_apartment(
        &self,
        user: &str,
        token: &str,
        apartment_id: i32,
    ) -> Result<(), ApiError> {
        let request = authenticated("GestioneAppartamenti_DisabilitaAppartamento", user, token)?
            .field("IdAppartamento", &apartment_id.to_string())?;
        let response = self.call(request, Repeat::Never).await?;
        response::check(
            &response,
            "GestioneAppartamenti_DisabilitaAppartamentoResult",
        )
    }

    async fn batch(
        &self,
        operation: &'static str,
        user: &str,
        token: &str,
        records: &[String],
        apartment: Option<i32>,
        repeat: Repeat,
    ) -> Result<BatchOutcome, ApiError> {
        if records.is_empty() {
            return Err(ApiError::InvalidRequest(
                "nessuna schedina da inviare".into(),
            ));
        }
        if records.len() > MAX_RECORDS {
            return Err(ApiError::InvalidRequest(format!(
                "{} schedine in un solo invio: il massimo è {MAX_RECORDS}",
                records.len()
            )));
        }
        let mut request =
            authenticated(operation, user, token)?.strings("ElencoSchedine", records)?;
        if let Some(id) = apartment {
            request = request.field("IdAppartamento", &id.to_string())?;
        }
        let response = self.call(request, repeat).await?;
        // Due livelli distinti: prima l'esito generale, poi quello di ogni riga.
        response::check(&response, &format!("{operation}Result"))?;
        response::batch(&response, records.len())
    }

    /// Esegue la chiamata, con eventuali nuovi tentativi, e restituisce `<Op>Response`.
    async fn call(&self, request: Request, repeat: Repeat) -> Result<Element, ApiError> {
        let operation = request.operation();
        let body = request.finish();
        let retries = match repeat {
            Repeat::Safe => self.max_retries,
            Repeat::Never => 0,
        };
        let mut delay = self.retry_backoff;
        let mut attempt = 0;
        loop {
            match self.post(operation, body.clone()).await {
                Err(error) if attempt < retries && is_transient(&error) => {
                    attempt += 1;
                    tracing::warn!(operation, attempt, %error, "chiamata fallita, nuovo tentativo");
                    tokio::time::sleep(delay).await;
                    delay = delay.saturating_mul(2);
                }
                result => return response::operation_response(&result?, operation),
            }
        }
    }

    /// Un singolo POST: restituisce il corpo di una risposta 2xx.
    async fn post(&self, operation: &str, body: String) -> Result<String, ApiError> {
        tracing::debug!(operation, "chiamata al web service");
        let response = self
            .http
            .post(self.endpoint.clone())
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static("text/xml; charset=utf-8"),
            )
            .header("SOAPAction", format!("\"AlloggiatiService/{operation}\""))
            .body(body)
            .send()
            .await
            .map_err(network_error)?;
        let status = response.status();
        let bytes = response.bytes().await;
        if !status.is_success() {
            // Lo stato è già noto: un corpo illeggibile non deve nasconderlo.
            let fault = bytes
                .ok()
                .and_then(|b| response::find_fault(&String::from_utf8_lossy(&b)));
            return Err(fault.map_or(ApiError::Http(status.as_u16()), ApiError::Fault));
        }
        String::from_utf8(bytes.map_err(network_error)?.into())
            .map_err(|_| ApiError::Malformed("il testo non è in UTF-8".into()))
    }
}

/// Richiesta con i due campi comuni a tutte le operazioni autenticate.
fn authenticated(operation: &'static str, user: &str, token: &str) -> Result<Request, ApiError> {
    Request::new(operation)
        .field("Utente", user)?
        .field("token", token)
}

/// Password e dati degli ospiti non devono viaggiare in chiaro sulla rete.
fn is_protected(endpoint: &Url) -> bool {
    let host = endpoint.host_str().unwrap_or_default();
    let is_loopback = || {
        host == "localhost"
            || host
                .trim_matches(['[', ']'])
                .parse::<IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
    };
    match endpoint.scheme() {
        "https" => true,
        "http" => is_loopback(),
        _ => false,
    }
}

fn is_transient(error: &ApiError) -> bool {
    matches!(
        error,
        ApiError::Network(_) | ApiError::Timeout | ApiError::Http(500..=599)
    )
}

/// Converte l'errore di reqwest includendo le cause, utili per la diagnosi.
fn network_error(error: reqwest::Error) -> ApiError {
    if error.is_timeout() {
        return ApiError::Timeout;
    }
    let error = error.without_url();
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        message.push_str(&format!(": {cause}"));
        source = cause.source();
    }
    ApiError::Network(message)
}
