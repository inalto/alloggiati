# Stack UI per app Rust multipiattaforma Alloggiati (verifiche del 2026-12-29)

## 0. Prove eseguite su questa macchina
- **TLS del portale.** `alloggiatiweb.poliziadistato.it` rifiuta TLS 1.3 e usa TLS 1.2. Ai client legacy assegna `AES256-SHA` (RSA/CBC, che rustls non supporta). Accetta però anche `ECDHE-RSA-AES128-GCM-SHA256` e `AES256-GCM-SHA384`.
- **reqwest funziona.** Un probe con reqwest 0.13 (rustls di default, Rust 1.100.0, Windows) ha scaricato il WSDL pubblico con HTTP 200 (28736 byte). Nessun metodo del servizio è stato chiamato.
- **Cross-compile Android.** Da Windows, con NDK 28.2.13676358, lo stesso probe con reqwest/rustls/aws-lc, `rusqlite` bundled, quick-xml, keyring-core e android-native-keyring-store compila per `aarch64-linux-android` senza cmake né nasm. Il binario non è stato eseguito su un dispositivo.
- **Toolchain locale.** Presenti JBR 17, i target Rust Android, le platform android-33/36/37 e Node 26. `tauri-cli` e `dx` non sono installati. `JAVA_HOME` e `NDK_HOME` non sono impostati nella shell.

## 1. Versioni correnti (crates.io, stable)
| Crate | Versione | MSRV |
|---|---|---|
| tauri / tauri-cli | 2.13.1 (3.0.0-alpha.7 in alpha) | 1.92 |
| tauri-build | 2.8.1 | 1.92 |
| plugin notification / store | 2.8.1 / 2.5.1 | 1.90 |
| plugin fs / dialog / http | 2.8.0 / 2.9.0 / 2.10.0 | 1.94 |
| plugin autostart / single-instance | 2.7.0 / 2.5.5 | 1.90 |
| plugin barcode-scanner / biometric / stronghold | 2.5.3 / 2.5.0 / 2.4.0 | 1.90 |
| dioxus / dioxus-cli | 0.7.10 (0.8.0-alpha.4) / 0.7.12 | |
| slint | 1.19.1 | 1.95 |
| egui / eframe | 0.38.1 | 1.95 |
| flutter_rust_bridge | 2.13.0 (Flutter stable 3.50.4) | |
| uniffi / crux_core | 0.33.0 / 0.20.0 | |

Fonte: `https://crates.io/api/v1/crates/<nome>`. Tauri 2.13: https://v2.tauri.app/blog/tauri-2.13/

## 2. Confronto

### Tauri 2.x (consigliato)
- **Mobile.** Android e iOS sono stabili dalla 2.0 (https://v2.tauri.app/blog/tauri-20/). Non tutti i plugin coprono il mobile.
- **Matrice plugin** (https://github.com/tauri-apps/plugins-workspace/tree/v2):
  - tutte le piattaforme: notification, store, dialog, http, sql, opener, log, deep-link
  - fs: desktop sì, mobile segnato "?" nella tabella
  - solo desktop: autostart, single-instance, updater
  - solo mobile: barcode-scanner, biometric
  - stronghold: mobile "?"
- **Keychain.** Non c'è un plugin ufficiale keychain/keystore. Si usa `keyring-core` dal Rust.
- **Fotocamera e galleria.** Non c'è un plugin ufficiale. Basta `<input type="file" accept="image/*" capture="environment">`: wry su Android gestisce `capture` con `ACTION_IMAGE_CAPTURE` e chiede il permesso CAMERA se è dichiarato nel manifest (https://github.com/tauri-apps/wry/blob/dev/src/android/kotlin/RustWebChromeClient.kt). barcode-scanner non serve per l'OCR di una carta d'identità.
- **Notifiche** (https://v2.tauri.app/plugin/notification/):
  - Su Android la schedulazione usa `AlarmManager`, con fallback inesatto se manca il permesso di exact alarm, e c'è un receiver di ripristino (https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/notification/android/src/main/java/TauriNotificationManager.kt).
  - Anche il codice iOS gestisce la schedulazione.
  - **Su desktop la schedulazione è ignorata** e la notifica parte subito (https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/notification/src/desktop.rs).
  - Su Windows le notifiche funzionano correttamente solo con l'app installata.
  - Alternativa di terzi: `tauri-plugin-notifications` 0.4.6 (schedulazione, push FCM/APNs). Non l'ho valutata a fondo.
- **Background.** Non c'è un plugin ufficiale. `tauri-plugin-background-service` 1.0.1 è di terzi (foreground service su Android, BGTaskScheduler su iOS). Per un download giornaliero è meglio un piccolo plugin proprio. La guida ai plugin mobile documenta Kotlin/Swift e la chiamata di Rust via JNI a WebView sospesa (https://v2.tauri.app/develop/plugins/develop-mobile/).
- **Dimensione.** Usa la WebView di sistema. Il progetto dichiara "meno di 600KB" per un'app minima (https://v2.tauri.app/start/); il nostro binario sarà più grande per TLS, SQLite e l'eventuale OCR.

### Dioxus 0.7
- Mobile dichiarato "first class", con rendering in WebView (WGPU sperimentale) (https://dioxuslabs.com/learn/0.7/guides/platforms/mobile).
- Dalla 0.7.4 ha FFI per plugin Kotlin/Java/Swift.
- Non ho trovato plugin ufficiali per notifiche o fotocamera. Esistono wrapper di terzi (https://github.com/g3techhq/g3-native-plugins) e `dioxus-notification` è a 0.0.0.
- Vantaggio: UI interamente in Rust. Svantaggio: background, notifiche e permessi vanno scritti in proprio.
- Scaffolding: `cargo install dioxus-cli`, `dx new alloggiati`, `dx serve --platform android|ios`.

### Slint 1.19
- **Android** tramite `android-activity` (`backend-android-activity-06`), con build `cargo apk`/`apk2`/`cargo ndk`+Gradle (https://docs.rs/slint/latest/slint/android/index.html).
- **iOS per Rust** è documentato: Winit+Skia, XcodeGen e macOS obbligatorio (https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/ios/).
- **Servizi di sistema** (notifiche, fotocamera, keychain, background): tutti via JNI/objc2 scritti a mano.
- **Licenza:** royalty-free per app proprietarie desktop/mobile con attribuzione, oppure GPLv3 o commerciale (https://slint.dev/pricing).

### egui/eframe 0.38.1
- Il README indica Linux, macOS, Windows, Android e web; iOS non è citato (https://github.com/emilk/egui/blob/main/crates/eframe/README.md).
- Poco adatto a form italiani lunghi e a un'integrazione nativa mobile. Sconsigliato.

### Flutter + flutter_rust_bridge
- È il più maturo per la UI mobile, con plugin correnti (API pub.dev):
  - `flutter_local_notifications` 23.2.0 (5 piattaforme)
  - `flutter_secure_storage` 11.2.0 (tutte)
  - `workmanager` 0.10.11 (Android, iOS, macOS; non Windows né Linux)
  - `camera` 0.12.2 (Android, iOS, web)
  - `image_picker` 1.2.4
- Contro: due linguaggi (Dart e Rust), codice generato, e l'utente chiede un software in Rust.
- Scaffolding: `cargo install flutter_rust_bridge_codegen`, `flutter_rust_bridge_codegen create alloggiati` (comandi a memoria, non ricontrollati).
- È il **piano B**, ragionevole se la UX mobile diventa prioritaria. Flutter risulta già installato in `C:\Users\alain\Flutter`.

### Core Rust + shell native (uniffi 0.33 / crux 0.20)
Dà il massimo controllo nativo (SwiftUI/Compose), ma richiede 3-5 UI separate. Sproporzionato per questo progetto. Conviene comunque tenere il core indipendente dalla UI.

## 3. Build
- **Android da Windows:** sì. Servono Android Studio, SDK, NDK, `JAVA_HOME`, `ANDROID_HOME`, `NDK_HOME` e i 4 target rustup (https://v2.tauri.app/start/prerequisites/).
- **iOS:** confermato che richiede macOS con Xcode completo; servono anche CocoaPods e i target `aarch64-apple-ios` e `aarch64-apple-ios-sim` (stessa pagina; la CLI dice che i comandi `ios` esistono solo su host macOS, https://v2.tauri.app/reference/cli/).
- **macOS:** build sul Mac. **Linux:** build su Linux, VM, WSL o CI.
- **Google Play:** supporto alle pagine da 16 KB obbligatorio per gli aggiornamenti dal **1 febbraio 2027** se l'app ha target Android 15+. NDK r28+ allinea di default (https://developer.android.com/guide/practices/page-sizes).

## 4. Crate consigliati
- **HTTP:** `reqwest` 0.13.5. La feature è ora `rustls` (non più `rustls-tls`), il provider di default è aws-lc-rs e il verificatore è `rustls-platform-verifier` (https://github.com/seanmonstar/reqwest/blob/master/CHANGELOG.md).
  - **Su Android il verificatore va inizializzato** prima di ogni richiesta, sia nell'Activity sia nel Worker in background: `rustls_platform_verifier::android::init_with_env(env, context)`.
  - Serve anche il componente Gradle `org.rustls:rustls-platform-verifier`, alla stessa versione del crate, con regola ProGuard (https://github.com/rustls/rustls-platform-verifier).
  - Alternativa senza init: `tls_certs_only(...)` con i root di `webpki-roots` 1.0.12.
  - Su iOS non serve setup.
  - Catena del server: `*.poliziadistato.it` → Telecom Italia Trust Technologies DV CA 2 → Sectigo R46 → USERTrust.
- **SOAP/XML:** `quick-xml` 0.43.0 con feature `serialize`. Envelope SOAP scritti a mano con escaping. Non serve un generatore SOAP.
  - Endpoint: `https://alloggiatiweb.poliziadistato.it/service/service.asmx` (WSDL pubblico).
  - Operazioni: `GenerateToken`, `Authentication_Test`, `Test`, `Send`, `Ricevuta`, `Tabella`, `GestioneAppartamenti_*`.
  - `Ricevuta` restituisce il PDF come array di byte per **gli ultimi 30 giorni escluso il corrente** (manuale WS Rev. 01 del 24/01/2022: https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Download/Manuali/MANUALEWS.pdf).
- **DB:** `rusqlite` 0.44.0 `bundled` + `rusqlite_migration` 2.9.0. È semplice, sincrono e compila per Android. `sqlx` 0.9.1 (MSRV 1.94) è sovradimensionato. `redb` 5.0.1 è Rust puro ma solo key-value, scomodo per lo storico e le query.
- **Credenziali:** `keyring-core` 1.1.1 con store per target (https://github.com/open-source-cooperative/keyring-core):

| Target | Store |
|---|---|
| Windows | `windows-native-keyring-store` 1.1.0 |
| macOS | `apple-native-keyring-store` 1.0.3, feature `keychain` (o `protected` se sandboxed) |
| iOS | `apple-native-keyring-store`, feature `protected` |
| Android | `android-native-keyring-store` 2.0.0 (Keystore + SharedPreferences, API 24+) |
| Linux | `zbus-secret-service-keyring-store` 2.1.0 |

  - **Non usare** il crate `keyring` 4.2.0 con le feature di default: il set `v1` non include né Android né lo store iOS.
  - Android: Tauri inizializza `ndk-context`. In un Worker headless usare `Store::new_with_context` (https://github.com/open-source-cooperative/android-native-keyring-store).
  - Stronghold non serve: richiede una password o chiave da custodire a sua volta.
- **Altro:** `tokio` 1.55.1, `serde` 1.0.230, `jiff` 1.1.1 (fuso Europe/Rome), `uuid` 1.30.0, `zeroize` 1.9.2, `secrecy` 0.10.3, `directories` 6.0.0 (CLI).

## 5. Esecuzione in background
La finestra di 30 giorni permette una strategia best-effort con **recupero dei giorni mancanti** (`sync_missing_receipts()` idempotente, eseguita a ogni avvio e resume).
- **Desktop:** tray + `autostart` + `single-instance` + scheduler interno che controlla l'orologio (regge la sospensione). In opzione un binario CLI headless lanciato da Task Scheduler, launchd o timer systemd.
- **Android:** `PeriodicWorkRequest` di WorkManager (intervallo minimo 15 minuti, orario non garantito) che chiama il core via JNI (https://developer.android.com/develop/background-work/background-tasks/persistent/getting-started/define-work).
- **iOS:** `BGTaskScheduler` (`BGAppRefreshTask`/`BGProcessingTask`). Decide il sistema quando eseguire, senza garanzia. Affiancare una notifica locale di promemoria e il recupero all'apertura.

## 6. Raccomandazione e workspace
**Tauri 2.13 + core Rust indipendente dalla UI.** UI in Svelte+TypeScript+Vite (form ricchi, camera via input HTML). Leptos è l'alternativa se si vuole solo Rust.

```
alloggiati/
  Cargo.toml                 # [workspace], resolver = "3"
  crates/
    alloggiati-api/          # SOAP: reqwest + quick-xml, tipi, errori
    alloggiati-domain/       # schedine, tracciato record, validazione, tabelle codici
    alloggiati-store/        # rusqlite + migrazioni, archivio ricevute PDF
    alloggiati-secrets/      # keyring-core + store per cfg(target_os)
    alloggiati-app/          # casi d'uso: invio, sync ricevute, scheduler
    alloggiati-ocr/          # trait + backend OCR/MRZ (feature flag)
    alloggiati-cli/          # headless per scheduler di sistema
  plugins/
    tauri-plugin-alloggiati-background/   # Kotlin WorkManager, Swift BGTask, JNI
  apps/desktop-mobile/
    src/                     # frontend
    src-tauri/               # lib.rs (#[cfg_attr(mobile, tauri::mobile_entry_point)]), capabilities, gen/
```

```powershell
cargo install create-tauri-app --locked
cargo install tauri-cli --version "^2.0.0" --locked
cargo create-tauri-app            # scegliere TypeScript / Svelte
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
cargo tauri android init
cargo tauri android dev
cargo tauri android build --apk   # oppure --aab
# solo su macOS
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
cargo tauri ios init
cargo tauri ios dev
cargo tauri ios build --export-method app-store-connect
# plugin mobile
cargo tauri plugin new alloggiati-background --android --ios
```
L'ultimo comando (`plugin new`) viene dalla mia conoscenza e va controllato con `--help`. Fonti scaffolding: https://v2.tauri.app/start/create-project/ e https://v2.tauri.app/reference/cli/

## Raccomandazione
Usare Tauri 2.13.1 con un workspace Cargo il cui core (API SOAP, dominio, storage, segreti, scheduler) non dipende dalla UI, frontend Svelte+TypeScript (Leptos se si vuole solo Rust), e un piccolo plugin proprio Kotlin/Swift per il background mobile. Crate: reqwest 0.13 con rustls (verificato contro il portale; su Android inizializzare rustls-platform-verifier), quick-xml, rusqlite bundled, keyring-core con store per piattaforma. Il download delle ricevute va progettato come sincronizzazione idempotente che recupera i giorni mancanti entro i 30 giorni, perché iOS non garantisce l'esecuzione in background e il plugin notifiche non schedula su desktop. Flutter+flutter_rust_bridge è il piano B.

## Incertezze
- Nessuna build iOS o macOS eseguita: compatibilità e comandi iOS vengono solo dalla documentazione.
- Il probe Android è stato solo compilato, non eseguito: runtime di rustls-platform-verifier, keyring e rusqlite su dispositivo non verificato.
- Dimensioni dei binari e degli APK/IPA non misurate; l'unico dato è la dichiarazione di Tauri (meno di 600KB per un'app minima).
- Supporto di tauri-plugin-fs e stronghold su mobile segnato '?' nella tabella ufficiale.
- Acquisizione da fotocamera via input HTML: verificata nel codice Android di wry (branch dev), non su iOS WKWebView (dove serve comunque NSCameraUsageDescription) né su dispositivo.
- La schedulazione notifiche su iOS è stata verificata solo cercando nel sorgente Swift; limiti e affidabilità non testati. La pagina Apple BGTaskScheduler non era leggibile, quindi il comportamento best-effort di iOS si basa su fonti secondarie e conoscenza pregressa.
- Versioni minime di iOS, Android e Xcode per gli store nel 2026/2027 non verificate su fonti primarie (un risultato di ricerca indica iOS 15 minimo per Tauri recente e Xcode 27).
- Plugin di terzi (tauri-plugin-notifications, tauri-plugin-background-service) non sottoposti ad audit.
- Comandi flutter_rust_bridge e `cargo tauri plugin new` citati a memoria.
- Il limite di dimensione dei segreti in Windows Credential Manager (circa 2560 byte, noto a memoria) va considerato se si salvano dati grandi: per la WSKEY e la password non dovrebbe incidere.
- Il server TLS del portale potrebbe cambiare configurazione: serve un test di connettività nel CI o una diagnostica nell'app.
- Se l'uso automatizzato del web service abbia vincoli contrattuali o di frequenza non è stato analizzato.
