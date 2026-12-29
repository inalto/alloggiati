//! Canali di notifica.

use std::{sync::Arc, time::Duration};

use alloggiati_store::Settings;
use reqwest::{Url, redirect};
use serde::Serialize;

const NTFY_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_TOPIC_LEN: usize = 64;

/// Motivo di una notifica.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationKind {
    ReceiptsDownloaded,
    CredentialsRejected,
    DraftNotSent,
    UncertainSubmission,
    ReceiptMissing,
    ReceiptExpiring,
}

impl NotificationKind {
    /// Testo fisso, l'unico che può uscire verso servizi di terzi.
    #[must_use]
    pub const fn generic_text(self) -> &'static str {
        match self {
            Self::ReceiptsDownloaded => "Nuove ricevute scaricate.",
            Self::CredentialsRejected => {
                "Accesso al servizio non riuscito: aggiorna le credenziali nell'app."
            }
            Self::DraftNotSent => "Ci sono arrivi da inviare: apri l'app.",
            Self::UncertainSubmission => "Un invio ha esito incerto: controlla sul portale.",
            Self::ReceiptMissing => "Manca una ricevuta: apri l'app.",
            Self::ReceiptExpiring => "Una ricevuta sta per non essere più scaricabile: apri l'app.",
        }
    }

    const fn is_urgent(self) -> bool {
        !matches!(self, Self::ReceiptsDownloaded | Self::ReceiptMissing)
    }
}

/// Notifica per l'utente. Non contiene mai dati degli ospiti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub title: String,
    pub body: String,
    pub kind: NotificationKind,
}

impl Notification {
    #[must_use]
    pub fn new(kind: NotificationKind, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            kind,
        }
    }
}

/// Canale di notifica. `notify` non deve bloccare.
pub trait Notifier: Send + Sync {
    fn notify(&self, n: Notification);
}

/// Non notifica nulla.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullNotifier;

impl Notifier for NullNotifier {
    fn notify(&self, _: Notification) {}
}

/// Inoltra a più canali.
#[derive(Clone, Default)]
pub struct MultiNotifier(Vec<Arc<dyn Notifier>>);

impl MultiNotifier {
    #[must_use]
    pub fn new(notifiers: Vec<Arc<dyn Notifier>>) -> Self {
        Self(notifiers)
    }
}

impl Notifier for MultiNotifier {
    fn notify(&self, n: Notification) {
        for notifier in &self.0 {
            notifier.notify(n.clone());
        }
    }
}

/// Errore dell'inoltro a ntfy. Non cita l'argomento, che vale come una password.
#[derive(Debug, thiserror::Error)]
pub enum NotifyError {
    #[error("indirizzo del server ntfy non valido")]
    InvalidServer,
    #[error("argomento ntfy non valido: usare da 1 a 64 lettere, cifre, - o _")]
    InvalidTopic,
    #[error("server ntfy non raggiungibile: {0}")]
    Network(String),
    #[error("il server ntfy ha risposto con lo stato HTTP {0}")]
    Http(u16),
}

/// Invia a un server ntfy il solo testo generico del tipo di notifica:
/// titolo e corpo originali restano sul dispositivo.
#[derive(Clone)]
pub struct NtfyNotifier {
    http: reqwest::Client,
    url: Url,
}

impl NtfyNotifier {
    /// `server` per esempio `https://ntfy.sh`.
    pub fn new(server: &str, topic: &str) -> Result<Self, NotifyError> {
        let topic = topic.trim();
        let valid = (1..=MAX_TOPIC_LEN).contains(&topic.len())
            && topic
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
        if !valid {
            return Err(NotifyError::InvalidTopic);
        }
        let url = Url::parse(&format!("{}/{topic}", server.trim().trim_end_matches('/')))
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https") && u.query().is_none())
            .ok_or(NotifyError::InvalidServer)?;
        let http = alloggiati_http::client_builder()
            .timeout(NTFY_TIMEOUT)
            .redirect(redirect::Policy::none())
            .build()
            .map_err(network_error)?;
        Ok(Self { http, url })
    }

    /// Canale descritto dalle impostazioni; `None` se l'argomento è vuoto.
    #[must_use]
    pub fn from_settings(settings: &Settings) -> Option<Result<Self, NotifyError>> {
        let topic = settings.ntfy_topic.as_deref()?.trim();
        (!topic.is_empty()).then(|| Self::new(&settings.ntfy_server, topic))
    }

    /// Invia e attende la risposta.
    pub async fn send(&self, kind: NotificationKind) -> Result<(), NotifyError> {
        let priority = if kind.is_urgent() { "high" } else { "default" };
        let response = self
            .http
            .post(self.url.clone())
            .header("Title", "Alloggiati")
            .header("Priority", priority)
            .body(kind.generic_text())
            .send()
            .await
            .map_err(network_error)?;
        let status = response.status();
        if status.is_success() {
            Ok(())
        } else {
            Err(NotifyError::Http(status.as_u16()))
        }
    }
}

fn network_error(error: reqwest::Error) -> NotifyError {
    NotifyError::Network(error.without_url().to_string())
}

impl Notifier for NtfyNotifier {
    /// Invia in secondo piano; richiede un runtime tokio.
    fn notify(&self, n: Notification) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            tracing::warn!("notifica ntfy non inviata: nessun runtime tokio");
            return;
        };
        let ntfy = self.clone();
        runtime.spawn(async move {
            if let Err(error) = ntfy.send(n.kind).await {
                tracing::warn!(%error, "notifica ntfy non inviata");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
    };

    #[derive(Default)]
    struct Recorder(Mutex<Vec<Notification>>);

    impl Notifier for Recorder {
        fn notify(&self, n: Notification) {
            self.0.lock().unwrap().push(n);
        }
    }

    #[test]
    fn multi_notifier_reaches_every_channel() {
        let (a, b) = (Arc::new(Recorder::default()), Arc::new(Recorder::default()));
        let n = Notification::new(NotificationKind::ReceiptMissing, "t", "b");
        MultiNotifier::new(vec![a.clone(), Arc::new(NullNotifier), b.clone()]).notify(n.clone());
        assert_eq!(*a.0.lock().unwrap(), std::slice::from_ref(&n));
        assert_eq!(*b.0.lock().unwrap(), [n]);
    }

    #[test]
    fn rejects_bad_configuration() {
        for topic in ["", "a/b", "a?b", "con spazi", &"x".repeat(65)] {
            assert!(matches!(
                NtfyNotifier::new("https://ntfy.sh", topic),
                Err(NotifyError::InvalidTopic)
            ));
        }
        for server in ["", "ntfy.sh", "ftp://ntfy.sh", "https://ntfy.sh?x="] {
            assert!(matches!(
                NtfyNotifier::new(server, "abc"),
                Err(NotifyError::InvalidServer)
            ));
        }
        assert!(NtfyNotifier::from_settings(&Settings::default()).is_none());
    }

    #[tokio::test]
    async fn ntfy_sends_only_generic_text() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/argomento"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let ntfy = NtfyNotifier::new(&format!("{}/", server.uri()), "argomento").unwrap();
        ntfy.notify(Notification::new(
            NotificationKind::CredentialsRejected,
            "Mario Rossi",
            "Hotel Bellavista",
        ));
        let requests = loop {
            let requests = server.received_requests().await.unwrap();
            if !requests.is_empty() {
                break requests;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        };
        assert_eq!(
            requests[0].body,
            NotificationKind::CredentialsRejected
                .generic_text()
                .as_bytes()
        );
        assert_eq!(requests[0].headers["Title"], "Alloggiati");
        assert_eq!(requests[0].headers["Priority"], "high");
    }

    #[tokio::test]
    async fn ntfy_reports_failures_without_the_topic() {
        let server = MockServer::start().await;
        let ntfy = NtfyNotifier::new(&server.uri(), "segreto").unwrap();
        let error = ntfy
            .send(NotificationKind::ReceiptMissing)
            .await
            .unwrap_err();
        assert!(matches!(error, NotifyError::Http(404)));
        drop(server);
        let ntfy = NtfyNotifier::new("http://127.0.0.1:1", "segreto").unwrap();
        let error = ntfy
            .send(NotificationKind::ReceiptMissing)
            .await
            .unwrap_err();
        assert!(matches!(error, NotifyError::Network(_)));
        assert!(!error.to_string().contains("segreto"));
    }
}
