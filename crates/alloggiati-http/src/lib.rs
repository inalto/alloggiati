//! Punto unico da cui nascono i client HTTPS.
//!
//! Di norma reqwest verifica i certificati con `rustls-platform-verifier`, che su
//! Android va inizializzato da Java con il `Context` e richiede un componente
//! Gradle: se manca, ogni richiesta fallisce. Lì si usano quindi le autorità
//! pubbliche di Mozilla incorporate nell'app, senza alcuna inizializzazione.
//! Conseguenze: le autorità installate a mano sul telefono non valgono, e
//! l'elenco si aggiorna solo con una nuova versione dell'app.

#![forbid(unsafe_code)]

/// Come `reqwest::Client::builder()`, ma utilizzabile su ogni piattaforma.
///
/// Nei crate del progetto va usata sempre al posto di quella di reqwest.
pub fn client_builder() -> reqwest::ClientBuilder {
    let builder = reqwest::Client::builder();
    #[cfg(target_os = "android")]
    let builder = builder.tls_certs_only(embedded_roots());
    builder
}

/// Autorità di certificazione pubbliche incorporate.
#[cfg(any(target_os = "android", test))]
fn embedded_roots() -> Vec<reqwest::Certificate> {
    webpki_root_certs::TLS_SERVER_ROOT_CERTS
        .iter()
        .filter_map(|der| reqwest::Certificate::from_der(der).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Il ramo Android gira anche qui, tranne la connessione.
    #[test]
    fn embedded_roots_build_a_client() {
        let roots = embedded_roots();
        assert_eq!(roots.len(), webpki_root_certs::TLS_SERVER_ROOT_CERTS.len());
        assert!(
            reqwest::Client::builder()
                .tls_certs_only(roots)
                .build()
                .is_ok()
        );
    }

    /// La catena del portale termina in USERTrust RSA (vedi `docs/ricerca/03`).
    #[test]
    fn embedded_roots_include_the_portal_authority() {
        let name = b"USERTrust RSA Certification Authority";
        assert!(
            webpki_root_certs::TLS_SERVER_ROOT_CERTS
                .iter()
                .any(|der| der.windows(name.len()).any(|w| w == name))
        );
    }
}
