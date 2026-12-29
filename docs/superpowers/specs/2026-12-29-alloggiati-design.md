# Alloggiati — design e contratto tra i moduli

Data: 2026-12-29. Fonti dei fatti di dominio: `docs/ricerca/01..05-*.md` (LEGGERLE: contengono envelope SOAP, offset del tracciato, codici errore, trappole). Dove questo documento e la ricerca divergono, vale questo documento.

## Intento

App multipiattaforma (Windows, macOS, Linux, Android, iOS) per gestori di strutture ricettive, che parla con il web service SOAP ufficiale di Alloggiati Web (Polizia di Stato).

- **Telefono**: registrare al volo l'ospite all'arrivo. "Nuovo arrivo" → foto del documento → campi precompilati → conferma → Test + Send. Semplice e intuitivo, una mano sola.
- **Desktop**: stesse funzioni + storico invii + scaricamento automatico schedulato delle ricevute PDF + notifiche.
- Lettura documento in locale, gratis, senza cloud.

## Non-obiettivi (v1)

NFC, push remote (FCM/APNs), gestionale prenotazioni, multi-account contemporanei nella UI (lo store però è già per-account), File Unico a 174 caratteri (si usa `GestioneAppartamenti_Test/_Send` con `IdAppartamento` int).

## Anti-obiettivi

- Mai ritentare `Send` in automatico dopo timeout/esito incerto (rischio doppio invio): stato `Incerto`, l'utente controlla "Analisi Invii" sul portale.
- Mai salvare su disco le foto dei documenti. Mai inviare dati personali a servizi terzi (ntfy riceve solo testi generici).
- Mai credenziali in chiaro su disco o nei log: solo portachiavi di sistema. `secrecy`/`zeroize` in memoria.
- Nessun retry automatico su errori di credenziali (codici 1–7): si sospende la sincronizzazione e si avvisa una volta.

## Approcci considerati

1. **Tauri 2 + core Rust + UI Svelte/TS** (scelto): unico stack maturo su 5 piattaforme con notifiche, fotocamera via `<input capture>`, WebView di sistema.
2. Dioxus 0.7 / Slint: UI tutta Rust ma notifiche, background, fotocamera e keychain da scrivere a mano su mobile.
3. Flutter + flutter_rust_bridge: UX mobile più matura, ma due linguaggi; piano B.

## Workspace

```
Cargo.toml                      # workspace, resolver "3", [workspace.dependencies]
crates/
  alloggiati-domain/            # schedina, tracciato 168, validazione, tabelle, traslitterazione
  alloggiati-api/               # client SOAP 1.1 (reqwest + quick-xml)
  alloggiati-docscan/           # MRZ, codice fiscale, estrazione da testo OCR, backend OCR
  alloggiati-store/             # SQLite (rusqlite bundled) + archivio PDF + segreti (keyring-core)
  alloggiati-app/               # casi d'uso: sessione/token, invio, sync ricevute, scheduler, notifiche
  alloggiati-cli/               # binario headless `alloggiati` (sync, test login, tabelle)
apps/alloggiati/                # Tauri 2: src/ (Svelte 5 + TS + Vite), src-tauri/
```

Regole generali: edition 2024, `#![forbid(unsafe_code)]` dove possibile, errori con `thiserror`, niente `unwrap`/`expect` fuori dai test, testi utente in italiano, identificatori di codice in inglese, date con `jiff` (fuso `Europe/Rome` per "oggi"/"ieri"), serde su tutti i tipi che attraversano il confine con la UI (`#[serde(rename_all = "camelCase")]`). Ogni crate ha test unitari; nessun test chiama il servizio reale.

Versioni (workspace.dependencies): reqwest 0.13 (default-features off; `rustls`, `charset`? no — solo `rustls`), quick-xml 0.43, rusqlite 0.44 (`bundled`), rusqlite_migration 2, keyring-core 1, tokio 1, serde 1, serde_json 1, thiserror 2, jiff 1 (con `serde`), base64 0.22, secrecy 0.10, zeroize 1, tracing 0.1, tauri 2. Se una versione non risolve, usare l'ultima stabile compatibile e annotarlo.

## alloggiati-domain (nessun I/O, nessuna dipendenza async)

Dati incorporati con `include_str!` da `crates/alloggiati-domain/data/`: `comuni.csv`, `stati.csv`, `documenti.csv`, `tipi_alloggiato.csv` (ufficiali, separatore `,`, CRLF) e `anpr_comuni.csv` (ANPR: `CODCATASTALE`, `DENOMINAZIONE_IT`, `SIGLAPROVINCIA`, `DATAISTITUZIONE`, `DATACESSAZIONE`, campi tra virgolette).

```rust
pub enum GuestType { Single=16, FamilyHead=17, GroupHead=18, FamilyMember=19, GroupMember=20 }
pub enum Sex { Male=1, Female=2 }
pub struct PlaceCode(String);            // 9 cifre, validato
pub struct Guest {
    pub guest_type: GuestType,
    pub arrival: jiff::civil::Date,
    pub nights: u8,                      // 1..=30
    pub surname: String, pub name: String,
    pub sex: Sex, pub birth_date: jiff::civil::Date,
    pub birth_comune: Option<PlaceCode>, // Some solo se nato in Italia
    pub birth_province: Option<String>,  // sigla 2 lettere, Some solo se nato in Italia
    pub birth_state: PlaceCode,          // Italia = 100000100
    pub citizenship: PlaceCode,
    pub document: Option<Document>,      // obbligatorio per 16/17/18, None per 19/20
}
pub struct Document { pub doc_type: String /*5 char*/, pub number: String, pub issue_place: PlaceCode }

pub fn transliterate(s: &str) -> String;           // ASCII maiuscolo: À→A', è→E' ... (apostrofo), ß→SS, ecc.
impl Guest {
    pub fn validate(&self, today: jiff::civil::Date) -> Result<(), Vec<ValidationError>>;
    pub fn to_record(&self) -> Result<String, RecordError>;   // esattamente 168 char ASCII
}
pub fn parse_record(line: &str) -> Result<Guest, RecordError>; // inverso, per test round-trip
pub fn validate_group(guests: &[Guest], today: Date) -> Result<(), Vec<GroupError>>;
pub fn build_records(guests: &[Guest]) -> Result<Vec<String>, RecordError>;
```

Regole del record (vedi `docs/ricerca/02`): padding a destra con spazi, `nights` a due cifre con zero iniziale, date `gg/mm/aaaa`, cognome troncato a 50 e nome a 30 dopo traslitterazione, campi documento = 34 spazi per 19/20, comune+provincia = 11 spazi se nato all'estero. Validazione: arrivo = oggi o ieri; nights 1..=30; documento presente sse tipo 16/17/18; nato in Italia ⇔ comune e provincia presenti; codici esistenti nelle tabelle; data di nascita non futura. Gruppo: 19 solo dopo un 17, 20 solo dopo un 18, 17/18 con almeno un componente, stessa data di arrivo e stesse notti del capo.

Tabelle:

```rust
pub struct Place { pub code: PlaceCode, pub name: String, pub province: String, pub end_validity: Option<Date>, pub kind: PlaceKind /*Comune|State*/ }
pub struct Tables { .. }
impl Tables {
    pub fn embedded() -> &'static Tables;                       // lazy, OnceLock
    pub fn from_csv(comuni:&str, stati:&str, documenti:&str) -> Result<Tables, TableError>; // accetta `,` e `;`
    pub fn search_places(&self, query:&str, kind: Option<PlaceKind>, valid_on: Option<Date>, limit: usize) -> Vec<&Place>; // prefisso, poi sottostringa, case/accent-insensitive; attivi prima
    pub fn place(&self, code:&str) -> Option<&Place>;
    pub fn document_types(&self) -> &[DocType];                 // codice + descrizione; i più comuni (IDELE, IDENT, PASOR, PATEN) per primi
    pub fn comune_by_belfiore(&self, belfiore:&str, birth: Date) -> Option<&Place>; // ANPR → nome+provincia valido alla data → codice Alloggiati
    pub fn state_by_iso3(&self, iso3:&str) -> Option<&Place>;   // codice ICAO/ISO alpha-3 (incl. "D" per Germania) → stato Alloggiati
    pub fn state_by_belfiore(&self, z_code:&str) -> Option<&Place>; // Z### → stato, per i casi coperti dalla mappa interna
}
pub const ITALY: &str = "100000100";
```

`state_by_iso3` usa una tabella statica scritta a mano ISO3 → codice Alloggiati; un test verifica che ogni codice esista in `stati.csv` e che siano coperti almeno tutti i paesi UE/Schengen, UK, USA, Canada, Svizzera, Cina, Giappone, India, Brasile, Argentina, Australia, Russia, Ucraina, Turchia, Marocco, Egitto, Albania.

## alloggiati-api

Client SOAP 1.1 scritto a mano. Endpoint di default `https://alloggiatiweb.poliziadistato.it/service/service.asmx`, sovrascrivibile (test con server finto). Header `Content-Type: text/xml; charset=utf-8`, `SOAPAction: "AlloggiatiService/<Op>"`. Timeout 60 s. Escape XML dei valori senza trim. Parsing namespace-agnostico per nome locale, elementi opzionali come `Option`.

```rust
pub struct Client { .. }                       // Clone, contiene reqwest::Client
impl Client {
    pub fn new() -> Result<Self, ApiError>;
    pub fn with_endpoint(url: impl Into<String>) -> Result<Self, ApiError>;
    pub async fn generate_token(&self, user:&str, password:&str, wskey:&str) -> Result<Token, ApiError>;
    pub async fn authentication_test(&self, user:&str, token:&str) -> Result<(), ApiError>;
    pub async fn test(&self, user:&str, token:&str, records:&[String], apartment: Option<i32>) -> Result<BatchOutcome, ApiError>;
    pub async fn send(&self, user:&str, token:&str, records:&[String], apartment: Option<i32>) -> Result<BatchOutcome, ApiError>;
    pub async fn table(&self, user:&str, token:&str, kind: TableKind) -> Result<String, ApiError>;   // CSV
    pub async fn receipt(&self, user:&str, token:&str, date: jiff::civil::Date) -> Result<Vec<u8>, ApiError>; // PDF verificato %PDF-
    pub async fn add_apartment(..) / disable_apartment(..)
}
pub struct Token { pub token: String, pub issued: jiff::Timestamp, pub expires: jiff::Timestamp }
pub struct BatchOutcome { pub valid_count: u32, pub rows: Vec<RowOutcome> }   // rows.len() == records.len() altrimenti ApiError::Malformed
pub struct RowOutcome { pub ok: bool, pub error: Option<ServiceError> }
pub struct ServiceError { pub code: Option<u16>, pub description: String, pub detail: String }
pub enum ApiError {
    Service(ServiceError),          // esito=false a livello operazione
    Network(String), Timeout,       // Timeout distinto: su send significa esito incerto
    Http(u16), Fault(String), Malformed(String),
}
impl ServiceError { pub fn kind(&self) -> ErrorKind }  // Credentials(1..=7) | TokenInvalid(9) | Row(11..=14) | Maintenance(60) | Receipt(51) | Other
```

`apartment: Some(id)` → operazioni `GestioneAppartamenti_Test/_Send` con `<IdAppartamento>`. `test`/`send` con più di 1000 righe → errore locale. Retry interno (max 3, backoff) SOLO per operazioni idempotenti (tutto tranne `send` e `add/disable_apartment`) e solo su errori di rete/5xx senza Fault. Base64 del PDF: togliere whitespace prima di decodificare. Test con server HTTP locale (es. `wiremock`) e fixture XML ricavate dagli esempi in `docs/ricerca/01`.

## alloggiati-docscan

Indipendente da `alloggiati-domain` (restituisce dati grezzi; la mappatura sui codici la fa `alloggiati-app`).

```rust
pub struct ScannedDocument {
    pub kind: Option<DocKind>,             // ItalianEId | Passport | IdCard | DrivingLicence | Unknown
    pub surname: Field<String>, pub given_names: Field<String>,
    pub sex: Field<SexGuess>, pub birth_date: Field<Date>,
    pub nationality_iso3: Field<String>, pub issuing_state_iso3: Field<String>,
    pub document_number: Field<String>, pub expiry: Field<Date>,
    pub fiscal_code: Field<String>,
    pub birth_place_belfiore: Field<String>,   // dal CF (H501, Z404…)
    pub birth_place_text: Field<String>,       // da OCR full-text / VLM
    pub issue_place_text: Field<String>,
    pub warnings: Vec<String>,                 // italiano
}
pub struct Field<T> { pub value: Option<T>, pub confidence: Confidence /*Verified|Likely|Guess*/, pub source: Source /*Mrz|FiscalCode|Ocr|Vlm*/ }

pub mod mrz  { pub fn parse(lines:&[&str]) -> Result<Mrz, MrzError>; pub fn find_in_text(text:&str) -> Option<Mrz>; } // TD1 3x30, TD2 2x36, TD3 2x44; check digit ICAO 9303; riparazione O↔0, I↔1, B↔8, S↔5, Z↔2 nei campi numerici/alfabetici verificata dai check digit; secolo della nascita dedotto (mai nel futuro)
pub mod fiscal_code { pub fn parse(cf:&str) -> Result<FiscalCode, CfError>; pub fn find_in_text(text:&str) -> Option<FiscalCode>; } // omocodia, carattere di controllo, sesso, data (secolo da hint), Belfiore
pub fn extract_from_text(text:&str, today: Date) -> ScannedDocument;  // MRZ + CF + euristiche etichette CIE ("COMUNE DI", "LUOGO DI NASCITA"…), controlli incrociati CF↔MRZ

#[async_trait] pub trait OcrEngine: Send + Sync { async fn recognize(&self, image:&[u8]) -> Result<String, OcrError>; fn name(&self)->&'static str; }
pub struct OcrsEngine;       // feature "ocrs" (default): crate `ocrs` + `rten`, modelli caricati da una directory; `ensure_models(dir, progress)` li scarica dagli URL ufficiali se mancano
pub struct OllamaVlm { pub base_url: String, pub model: String }  // feature "ollama": POST /api/chat con immagine base64, format JSON, prompt di estrazione; `is_available()`
pub async fn scan(image:&[u8], ocr:&dyn OcrEngine, vlm: Option<&OllamaVlm>, today: Date) -> Result<ScannedDocument, ScanError>;
```

Regole: i valori verificati dalla MRZ non vengono mai sovrascritti da OCR/VLM; il VLM riempie solo i campi vuoti con confidenza `Guess`. Immagini solo in memoria. Decodifica immagine con il crate `image` (jpeg, png, webp), ridimensionamento lato lungo ≤ 2000 px, prova anche ruotata di 180° se non trova MRZ. Test MRZ col facsimile CIE ministeriale in `docs/ricerca/04` e con esempi ICAO TD3.

## alloggiati-store

```rust
pub struct Store { .. }   // rusqlite Connection in Mutex; Send + Sync
impl Store {
    pub fn open(data_dir:&Path) -> Result<Store, StoreError>;   // data_dir/alloggiati.db, WAL, migrazioni
    pub fn open_in_memory() -> Result<Store, StoreError>;
    // account
    pub fn accounts(&self) -> Result<Vec<Account>>; pub fn upsert_account(&self, a:&Account); pub fn delete_account(&self, id)
    // impostazioni chiave/valore JSON tipizzate
    pub fn settings(&self) -> Result<Settings>; pub fn save_settings(&self, s:&Settings)
    // arrivi (bozze e inviati)
    pub fn save_arrival(&self, a:&Arrival) -> Result<i64>; pub fn arrival(&self,id); pub fn arrivals(&self, filter: ArrivalFilter); pub fn delete_arrival(&self,id);
    pub fn mark_arrival(&self, id, status: ArrivalStatus, outcome: Option<&str /*json*/>);
    pub fn purge_guest_data(&self, sent_before: Date) -> Result<usize>;   // anonimizza gli ospiti degli arrivi inviati (obbligo di cancellazione dopo la ricevuta)
    // ricevute
    pub fn receipt_state(&self, account_id, date) ; pub fn set_receipt_state(&self, account_id, date, ReceiptState, path: Option<&Path>);
    pub fn receipts(&self, account_id) -> Result<Vec<ReceiptRow>>;
    // registro eventi/sync
    pub fn log_event(&self, e:&Event); pub fn events(&self, limit) ;
}
pub struct Account { pub id: i64, pub label: String, pub username: String, pub kind: AccountKind /*Single|Apartments*/, pub default_apartment: Option<i32> }
pub struct Arrival { pub id: Option<i64>, pub account_id: i64, pub apartment_id: Option<i32>, pub guests_json: String, pub arrival_date: Date, pub status: ArrivalStatus, pub created_at, pub sent_at, pub outcome_json: Option<String> }
pub enum ArrivalStatus { Draft, Sent, PartiallySent, Uncertain, Failed }
pub enum ReceiptState { Downloaded, NoSubmissions, Error }
pub struct Settings { pub receipts_dir: Option<PathBuf>, pub auto_sync: bool, pub sync_hour: u8 /*default 9*/, pub notify_receipts: bool, pub notify_reminders: bool, pub ntfy_topic: Option<String>, pub ntfy_server: String, pub ocr_enabled: bool, pub ollama_enabled: bool, pub ollama_url: String, pub ollama_model: String, pub purge_after_receipt: bool /*default true*/ }

pub mod secrets {   // keyring-core con store nativo per target_os; trait SecretStore + implementazione in memoria per i test
    pub struct Credentials { pub password: SecretString, pub wskey: SecretString }
    pub trait SecretStore: Send + Sync { fn get(&self, username:&str)->Result<Option<Credentials>>; fn set(&self, username:&str, c:&Credentials)->Result<()>; fn delete(&self, username:&str)->Result<()>; }
    pub fn platform_store() -> Result<Box<dyn SecretStore>, SecretError>;
    pub struct MemoryStore;
}
pub fn receipt_path(dir:&Path, username:&str, date: Date) -> PathBuf;  // <dir>/<utente sanificato>/<aaaa>/<utente>_<aaaa-mm-gg>.pdf
pub fn write_atomic(path:&Path, bytes:&[u8]) -> io::Result<()>;        // tmp + rename
```

`alloggiati-store` NON dipende da `alloggiati-domain` (gli ospiti sono JSON opaco).

## alloggiati-app

Dipende da tutti i crate precedenti. Nessuna dipendenza da Tauri.

```rust
pub struct App { .. }   // Arc interno; costruito con Store, Box<dyn SecretStore>, api::Client, Arc<dyn Notifier>, data_dir
impl App {
    pub async fn login_check(&self, account_id) -> Result<LoginInfo, AppError>;      // GenerateToken + Authentication_Test
    pub async fn session(&self, account_id) -> Result<Session, AppError>;            // token in cache fino a expires-5min; su codice 9 rigenera una sola volta
    pub async fn submit_arrival(&self, arrival_id, mode: SubmitMode /*TestOnly|TestThenSend*/) -> Result<SubmitReport, AppError>;
    pub async fn sync_receipts(&self, account_id, today: Date) -> Result<SyncReport, AppError>; // per ogni data in [oggi-30, ieri] non Downloaded: Ricevuta; pausa 500ms; scrittura atomica; stati; purge se configurato
    pub async fn sync_all(&self) -> Vec<(i64, Result<SyncReport, AppError>)>;
    pub fn sync_due(&self, now: Zoned) -> bool;                                       // auto_sync && ora >= sync_hour && ultimo sync riuscito non oggi
    pub async fn refresh_apartments(&self, account_id) -> Result<Vec<Apartment>>;    // Tabella(ListaAppartamenti), separatore `;`, ID da 0
    pub fn map_scan(&self, scan:&ScannedDocument, today: Date) -> GuestDraft;         // ISO3→stato, Belfiore→comune, tipo documento (CIE→IDELE, passaporto→PASOR, altra carta→IDENT), rilascio = stato emittente se estero
    pub fn pending_reminders(&self, now) -> Vec<Reminder>;                            // bozze con arrivo oggi/ieri non inviate; ricevute mancanti per giorni con invii; ricevute a rischio finestra (≥25 giorni)
}
pub trait Notifier: Send + Sync { fn notify(&self, n: Notification); }   // Notification { title, body, kind }
pub struct NtfyNotifier; pub struct MultiNotifier; pub struct NullNotifier;
```

`submit_arrival`: valida in locale → `test` → se tutte le righe ok e mode=TestThenSend → `send`. Timeout/errore di rete su `send` ⇒ `ArrivalStatus::Uncertain`, nessun retry. Esito per riga salvato in `outcome_json`. Lock per-account contro invii/sync concorrenti; lock file tra processi per la sync (`data_dir/sync.lock`).

Sync ricevute: errore di credenziali ⇒ stop, evento, una notifica, `sync_paused=true` finché le credenziali non vengono risalvate. Codice 51 / PDF vuoto ⇒ `NoSubmissions` per date più vecchie di ieri (ritentabile finché in finestra se il registro locale ha invii quel giorno); errori di rete ⇒ `Error`, si ritenta al giro dopo.

## alloggiati-cli

`alloggiati [--data-dir DIR] <comando>`: `sync` (tutti gli account, exit 0/1/2 = ok/rete/credenziali), `login-check`, `accounts list|add|remove` (password e WSKEY chieste a terminale senza eco o da env `ALLOGGIATI_PASSWORD`/`ALLOGGIATI_WSKEY`), `tables search <testo>`, `record check <file>` (valida righe da 168), `scan <immagine>` (stampa JSON dell'estrazione). Parsing argomenti con `clap`.

## apps/alloggiati (Tauri 2)

`src-tauri`: comandi sottili sopra `alloggiati-app`, stato `App` gestito, plugin `notification`, `dialog`, `opener`; su desktop `autostart`, `single-instance`, tray con menu (Apri, Sincronizza ora, Esci), avvio `--hidden`, tick ogni 15 min che chiama `sync_due` → `sync_all` e `pending_reminders` → notifiche. Su mobile: sync e promemoria all'avvio e al resume. `TauriNotifier` implementa `Notifier`. Identificatore `it.inalto.alloggiati`.

UI (Svelte 5, TypeScript, mobile-first, tema chiaro/scuro di sistema, tutto in italiano):

1. **Home**: grande pulsante "Nuovo arrivo"; stato (ultima sincronizzazione, promemoria, bozze da inviare).
2. **Nuovo arrivo**: tipo (ospite singolo / famiglia / gruppo), data arrivo (oggi/ieri), notti, appartamento se account Appartamenti; lista ospiti; per ogni ospite "Scansiona documento" (`<input type="file" accept="image/*" capture="environment">`) o inserimento manuale; campi precompilati con evidenza dei campi da controllare (confidenza non `Verified`); autocompletamento comuni/stati con provincia; "Verifica" e "Invia"; esito riga per riga.
3. **Arrivi**: bozze e storico con stato.
4. **Ricevute**: elenco per data con stato, "Sincronizza ora", apri PDF / cartella.
5. **Impostazioni**: account (utente, password, WSKEY, tipo), test accesso, cartella ricevute, sincronizzazione automatica e ora, avvio automatico, notifiche, ntfy, OCR (scarica modelli), Ollama.

## Lasciato al costruttore

Schema SQL, struttura interna dei moduli, stile visivo (sobrio, leggibile, pulsanti grandi), testi dei messaggi.

## Fase 2 (non in questa consegna)

Plugin Kotlin WorkManager / Swift BGTask per la sync in background su mobile; job di sistema con il CLI; OCR nativo (Apple Vision, ML Kit); NFC.
