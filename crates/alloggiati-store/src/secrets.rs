//! Password e WSKEY nel portachiavi di sistema.
//!
//! Per ogni utente c'è una sola voce, servizio [`SERVICE`], con un JSON
//! `{"password":…,"wskey":…}`. Le chiamate sono bloccanti: da codice async
//! usare un thread dedicato (es. `spawn_blocking`).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use keyring_core::{CredentialStore, Entry};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// Nome del servizio nel portachiavi.
pub const SERVICE: &str = "it.inalto.alloggiati";

/// Risultato delle operazioni sui segreti.
pub type Result<T> = std::result::Result<T, SecretError>;

/// Errore del portachiavi. Non contiene mai il segreto, nemmeno in `Debug`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SecretError {
    #[error("portachiavi di sistema non accessibile (bloccato o non disponibile): {0}")]
    Unavailable(String),
    #[error("errore del portachiavi di sistema: {0}")]
    Platform(String),
    #[error("le credenziali salvate non sono leggibili: inserirle di nuovo")]
    Corrupted,
    #[error("il nome utente è vuoto")]
    EmptyUsername,
    #[error("le credenziali sono troppo lunghe per il portachiavi di sistema")]
    TooLong,
    #[error("nessun portachiavi supportato su questo sistema operativo")]
    Unsupported,
}

impl From<keyring_core::Error> for SecretError {
    fn from(error: keyring_core::Error) -> Self {
        use keyring_core::Error as E;
        // Solo testo: alcune varianti portano con sé i byte del segreto.
        match error {
            E::NoStorageAccess(source) => Self::Unavailable(source.to_string()),
            E::BadEncoding(_) | E::BadDataFormat(..) => Self::Corrupted,
            E::TooLong(..) => Self::TooLong,
            E::Ambiguous(entries) => Self::Platform(format!(
                "trovate {} voci per lo stesso utente",
                entries.len()
            )),
            other => Self::Platform(other.to_string()),
        }
    }
}

/// Segreti di un'utenza.
#[derive(Debug, Clone)]
pub struct Credentials {
    pub password: SecretString,
    pub wskey: SecretString,
}

impl Credentials {
    /// Costruisce le credenziali da testo in chiaro.
    #[must_use]
    pub fn new(password: impl Into<String>, wskey: impl Into<String>) -> Self {
        Self {
            password: SecretString::from(password.into()),
            wskey: SecretString::from(wskey.into()),
        }
    }

    fn to_json(&self) -> Result<Zeroizing<String>> {
        #[derive(Serialize)]
        struct Out<'a> {
            password: &'a str,
            wskey: &'a str,
        }
        let out = Out {
            password: self.password.expose_secret(),
            wskey: self.wskey.expose_secret(),
        };
        serde_json::to_string(&out)
            .map(Zeroizing::new)
            .map_err(|_| SecretError::Corrupted)
    }

    fn from_json(json: &str) -> Result<Self> {
        #[derive(Deserialize)]
        struct In {
            password: SecretField,
            wskey: SecretField,
        }
        #[derive(Deserialize)]
        #[serde(from = "String")]
        struct SecretField(SecretString);
        impl From<String> for SecretField {
            fn from(value: String) -> Self {
                Self(value.into())
            }
        }
        // L'errore di serde può citare il contenuto: non va propagato.
        let In { password, wskey } =
            serde_json::from_str(json).map_err(|_| SecretError::Corrupted)?;
        Ok(Self {
            password: password.0,
            wskey: wskey.0,
        })
    }
}

/// Archivio di credenziali, indicizzato per nome utente.
pub trait SecretStore: Send + Sync {
    /// Credenziali dell'utente, `None` se non salvate.
    fn get(&self, username: &str) -> Result<Option<Credentials>>;
    /// Salva o sostituisce le credenziali.
    fn set(&self, username: &str, credentials: &Credentials) -> Result<()>;
    /// Cancella le credenziali; non è un errore se non esistono.
    fn delete(&self, username: &str) -> Result<()>;
}

fn check_username(username: &str) -> Result<()> {
    if username.is_empty() {
        Err(SecretError::EmptyUsername)
    } else {
        Ok(())
    }
}

/// Archivio in memoria, per i test.
#[derive(Debug, Default)]
pub struct MemoryStore {
    entries: Mutex<HashMap<String, Credentials>>,
}

impl MemoryStore {
    /// Archivio vuoto.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Credentials>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, username: &str) -> Result<Option<Credentials>> {
        check_username(username)?;
        Ok(self.lock().get(username).cloned())
    }

    fn set(&self, username: &str, credentials: &Credentials) -> Result<()> {
        check_username(username)?;
        self.lock().insert(username.to_owned(), credentials.clone());
        Ok(())
    }

    fn delete(&self, username: &str) -> Result<()> {
        check_username(username)?;
        self.lock().remove(username);
        Ok(())
    }
}

/// Archivio sopra uno store di `keyring-core`.
struct KeyringStore {
    store: Arc<CredentialStore>,
    modifiers: HashMap<&'static str, &'static str>,
}

impl KeyringStore {
    fn entry(&self, username: &str) -> Result<Entry> {
        check_username(username)?;
        let modifiers = (!self.modifiers.is_empty()).then_some(&self.modifiers);
        Ok(self.store.build(SERVICE, username, modifiers)?)
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, username: &str) -> Result<Option<Credentials>> {
        match self.entry(username)?.get_password() {
            Ok(json) => Credentials::from_json(&Zeroizing::new(json)).map(Some),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn set(&self, username: &str, credentials: &Credentials) -> Result<()> {
        let json = credentials.to_json()?;
        Ok(self.entry(username)?.set_password(&json)?)
    }

    fn delete(&self, username: &str) -> Result<()> {
        match self.entry(username)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

/// Portachiavi nativo del sistema operativo.
///
/// Windows: Credential Manager; macOS: Portachiavi login; iOS: Protected Data;
/// Linux: Secret Service; Android: Keystore + SharedPreferences. Su Android
/// `ndk-context` deve essere già inizializzato (lo fa Tauri), altrimenti va in panic.
pub fn platform_store() -> Result<Box<dyn SecretStore>> {
    let (store, modifiers) = native_store()?;
    Ok(Box::new(KeyringStore {
        store,
        modifiers: modifiers.iter().copied().collect(),
    }))
}

type NativeStore = (
    Arc<CredentialStore>,
    &'static [(&'static str, &'static str)],
);

#[cfg(target_os = "windows")]
fn native_store() -> Result<NativeStore> {
    // `Local`: la voce non segue l'utente sugli altri PC del dominio.
    Ok((
        windows_native_keyring_store::Store::new()?,
        &[("persistence", "Local")],
    ))
}

#[cfg(target_os = "macos")]
fn native_store() -> Result<NativeStore> {
    Ok((apple_native_keyring_store::keychain::Store::new()?, &[]))
}

#[cfg(target_os = "ios")]
fn native_store() -> Result<NativeStore> {
    // Leggibile anche a schermo bloccato (sync in background), mai fuori dal dispositivo.
    Ok((
        apple_native_keyring_store::protected::Store::new()?,
        &[("access-policy", "AfterFirstUnlockThisDeviceOnly")],
    ))
}

#[cfg(target_os = "linux")]
fn native_store() -> Result<NativeStore> {
    Ok((zbus_secret_service_keyring_store::Store::new()?, &[]))
}

#[cfg(target_os = "android")]
fn native_store() -> Result<NativeStore> {
    Ok((android_native_keyring_store::Store::new()?, &[]))
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "ios",
    target_os = "linux",
    target_os = "android"
)))]
fn native_store() -> Result<NativeStore> {
    Err(SecretError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_keyring() -> KeyringStore {
        KeyringStore {
            store: keyring_core::mock::Store::new().unwrap(),
            modifiers: HashMap::new(),
        }
    }

    fn assert_credentials(store: &dyn SecretStore, user: &str, password: &str, wskey: &str) {
        let c = store.get(user).unwrap().unwrap();
        assert_eq!(c.password.expose_secret(), password);
        assert_eq!(c.wskey.expose_secret(), wskey);
    }

    /// Ciclo completo, valido per ogni implementazione.
    fn exercise(store: &dyn SecretStore, user: &str) {
        let other = format!("{user}-altro");
        assert!(store.get(user).unwrap().is_none());
        store.delete(user).unwrap();

        store
            .set(user, &Credentials::new("p\"à€\\ 1", "chiave=="))
            .unwrap();
        store.set(&other, &Credentials::new("altra", "k2")).unwrap();
        assert_credentials(store, user, "p\"à€\\ 1", "chiave==");

        store.set(user, &Credentials::new("nuova", "k3")).unwrap();
        assert_credentials(store, user, "nuova", "k3");

        store.delete(user).unwrap();
        assert!(store.get(user).unwrap().is_none());
        assert_credentials(store, &other, "altra", "k2");
        store.delete(&other).unwrap();
        assert!(store.get(&other).unwrap().is_none());
    }

    #[test]
    fn memory_store_round_trip() {
        exercise(&MemoryStore::new(), "utente");
    }

    #[test]
    fn keyring_store_round_trip() {
        exercise(&mock_keyring(), "utente");
    }

    #[test]
    fn keyring_entry_is_single_json_value() {
        let store = mock_keyring();
        store.set("utente", &Credentials::new("pw", "ws")).unwrap();
        let raw = store.entry("utente").unwrap().get_password().unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value, serde_json::json!({"password": "pw", "wskey": "ws"}));
    }

    #[test]
    fn corrupted_entry_is_reported_without_leaking() {
        let store = mock_keyring();
        for raw in [
            "segretissimo",
            r#"{"password":"segretissimo"}"#,
            r#""segretissimo""#,
        ] {
            store.entry("utente").unwrap().set_password(raw).unwrap();
            let err = store.get("utente").unwrap_err();
            assert!(matches!(err, SecretError::Corrupted));
            assert!(!format!("{err:?} {err}").contains("segretissimo"));
        }
        let err = SecretError::from(keyring_core::Error::BadEncoding(b"segretissimo".to_vec()));
        assert!(matches!(err, SecretError::Corrupted));
    }

    #[test]
    fn empty_username_is_rejected() {
        for store in [&MemoryStore::new() as &dyn SecretStore, &mock_keyring()] {
            assert!(matches!(store.get(""), Err(SecretError::EmptyUsername)));
            assert!(matches!(store.delete(""), Err(SecretError::EmptyUsername)));
            let c = Credentials::new("a", "b");
            assert!(matches!(store.set("", &c), Err(SecretError::EmptyUsername)));
        }
    }

    #[test]
    fn debug_redacts_secrets() {
        let text = format!("{:?}", Credentials::new("segretissimo", "chiavissima"));
        assert!(!text.contains("segretissimo") && !text.contains("chiavissima"));
    }

    /// Tocca il portachiavi reale con credenziali finte. A mano:
    /// `cargo test -p alloggiati-store -- --ignored platform_store`
    #[test]
    #[ignore = "scrive nel portachiavi di sistema"]
    fn platform_store_round_trip() {
        let store = platform_store().unwrap();
        let user = format!("test-finto-{}", std::process::id());
        exercise(store.as_ref(), &user);
    }
}
