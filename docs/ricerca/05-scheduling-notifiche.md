## Download schedulato e notifiche (Tauri 2), stato a fine 2026

### 0. Fatti di dominio che condizionano il design

**Ricevute via Web Service** ([MANUALEWS, Rev. 01 del 24/01/2022](https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Download/Manuali/MANUALEWS.pdf))
- Endpoint: `https://alloggiatiweb.poliziadistato.it/service/service.asmx` (WSDL con `?wsdl`), SOAP 1.2.
- `GenerateToken(Utente, Password, WsKey)` restituisce `issued`, `expires`, `token`. Nell'esempio del manuale il token dura 1 ora.
- `Ricevuta(Utente, token, Data)` restituisce `PDF` (array di byte) più l'esito. Vale per gli **ultimi 30 giorni, escluso il giorno corrente**.

**Portale** ([manuale utente](https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Download/Manuali/manuale.pdf))
- Ci sono ricevute solo per i giorni con trasmissioni. Sono PDF con QR code.
- La data di arrivo può essere solo oggi o ieri.
- Invio entro 24 ore dall'arrivo, oppure entro 6 ore se il soggiorno non supera le 24 ore.
- A ogni cambio password va rigenerata la WSKEY, e se ne può generare una sola al giorno.
- La home del portale mostra la data dell'ultimo cambio password.

**FAQ della Questura di Siena** ([FAQ 2023](https://questure.poliziadistato.it/statics/24/domande-frequenti-faq-2023.pdf?lang=it), FAQ 10)
- Le ricevute vanno conservate **5 anni**.
- Non contengono le generalità degli ospiti, solo il numero di schedine.
- Oltre i 30 giorni non si possono richiedere.

**Scadenza password:** né il manuale né le FAQ lette indicano un intervallo. I "3 mesi / 90 giorni" vengono solo da siti terzi, discordanti. Non va scritto nel codice: rilevare l'errore di login, con un eventuale promemoria opzionale configurabile.

**Conseguenza di design:** non serve un orario preciso. Serve una funzione `sync()` idempotente in un crate `core`, senza dipendenze da Tauri:
1. Per ogni data in `[oggi-30, ieri]` (fuso Europe/Rome) senza PDF locale, chiama `Ricevuta`.
2. Scrive il file in modo atomico (tmp + rename).
3. Registra lo stato e restituisce eventi (`Downloaded`, `AuthFailed`, `Missing`, ...).

Un giorno saltato si recupera da solo. Vanno aggiunti un lock tra processi e **nessun retry automatico su errore di credenziali**.

### 1. Versioni (API crates.io, 29/12/2026)

| Crate | Versione (data) |
|---|---|
| tauri | 2.13.1 (2026-12-13) |
| tauri-plugin-notification | 2.8.1 (2026-11-10) |
| tauri-plugin-autostart | 2.7.0 (2026-10-14) |
| tauri-plugin-single-instance | 2.5.5 |
| tokio | 1.55.1 |
| tokio-cron-scheduler | 0.15.1 (2025-10-28) |
| notify-rust | 4.19.1 |
| reqwest | 0.13.5 |
| lettre | 0.11.27 |
| teloxide | 0.17.0 (2025-07) |
| keyring | 4.2.0 |
| jni | 0.22.5 |
| tauri-plugin-background-service (terze parti) | 1.0.1 |
| tauri-plugin-notifications (terze parti, Choochmeque) | 0.4.6 |

Android: WorkManager **2.12.0** (23/09/2026, minSdk 24) ([release notes](https://developer.android.com/jetpack/androidx/releases/work)).

### 2. Desktop

| | A. Tray + autostart + timer interno | B. Job di sistema + `app --sync` headless |
|---|---|---|
| Pro | Un solo codice per 3 OS, niente privilegi, notifiche dallo stesso processo | Funziona anche con l'app chiusa o andata in crash, nessun processo residente |
| Contro | L'utente può chiudere l'app. Parte solo dopo il login | Tre implementazioni, path da aggiornare se l'app si sposta, notifiche e portachiavi più delicati |

**Raccomandazione:** A come default. B come opzione avanzata, in una seconda fase.

[Autostart](https://v2.tauri.app/plugin/autostart/) e [tray](https://v2.tauri.app/learn/system-tray/) (feature `tray-icon`; su Linux gli eventi click non arrivano, va usato il menu):
```rust
#[cfg(desktop)]
app.handle().plugin(tauri_plugin_autostart::init(
    tauri_plugin_autostart::MacosLauncher::LaunchAgent,
    Some(vec!["--hidden"]),
))?;
// poi: app.autolaunch().enable()  (trait tauri_plugin_autostart::ManagerExt)

tauri::async_runtime::spawn(async move {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(15 * 60));
    loop {
        tick.tick().await;
        if core.is_due(chrono::Local::now()) { let _ = core.sync().await; }
    }
});
```
Preferisco un tick breve che confronta l'ora di sistema a un cron: regge sospensione e cambio d'ora senza dipendere dal comportamento dello scheduler. Non ho verificato come `tokio-cron-scheduler` si comporti dopo la sospensione. Aggiungere `single-instance`.

**Windows** ([schtasks](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/schtasks-create)). La riga di comando non espone tutte le impostazioni, quindi usare `/xml`:
- [`StartWhenAvailable`](https://learn.microsoft.com/en-us/windows/win32/taskschd/taskschedulerschema-startwhenavailable-settingstype-element) ha default `false`: va messo `true` per recuperare le esecuzioni perse.
- [`DisallowStartIfOnBatteries`](https://learn.microsoft.com/en-us/windows/win32/taskschd/taskschedulerschema-disallowstartifonbatteries-settingstype-element) ha default `true`: va messo `false`, per i portatili.

```rust
std::process::Command::new("schtasks")
    .args(["/Create", "/TN", "AlloggiatiSync", "/XML"]).arg(&xml_path).arg("/F")
    .status()?;
```
Il task deve girare come utente corrente e solo a utente connesso, così accede alle sue credenziali. Il binario GUI deve usare `windows_subsystem = "windows"` per non aprire una console.

**macOS**: LaunchAgent in `~/Library/LaunchAgents/it.example.alloggiati.sync.plist`
```xml
<key>Label</key><string>it.example.alloggiati.sync</string>
<key>ProgramArguments</key><array><string>/Applications/App.app/Contents/MacOS/app</string><string>--sync</string></array>
<key>StartCalendarInterval</key><dict><key>Hour</key><integer>9</integer><key>Minute</key><integer>0</integer></dict>
<key>RunAtLoad</key><true/>
```
Si registra con `launchctl bootstrap gui/$UID <plist>` e si rimuove con `bootout`. Secondo la [man page](https://keith.github.io/xcode-man-pages/launchd.plist.5.html), un job perso per sospensione parte al risveglio, e più scadenze vengono fuse in una. A computer spento viene perso (riportato nei [forum Apple](https://developer.apple.com/forums/thread/52369)), da cui `RunAtLoad`.

**Linux**: unità utente in `~/.config/systemd/user/`
```ini
# alloggiati.service
[Service]
Type=oneshot
ExecStart=/usr/bin/alloggiati --sync
# alloggiati.timer
[Timer]
OnCalendar=*-*-* 09:00
Persistent=true
RandomizedDelaySec=15min
[Install]
WantedBy=timers.target
```
Poi `systemctl --user daemon-reload && systemctl --user enable --now alloggiati.timer`. [`Persistent=true`](https://www.freedesktop.org/software/systemd/man/latest/systemd.timer.html) recupera le esecuzioni perse. Senza `loginctl enable-linger` il timer vive solo con la sessione. Il Secret Service può non essere sbloccato. Cron è solo un ripiego, perché non recupera.

### 3. Android

**Limiti**
- [Periodic work](https://developer.android.com/develop/background-work/background-tasks/persistent/getting-started/define-work): minimo 15 minuti, orario non esatto, vincoli di rete disponibili.
- [Doze](https://developer.android.com/training/monitoring-device-state/doze-standby): rete sospesa e WorkManager fermo fino alle finestre di manutenzione.
- [Standby bucket](https://developer.android.com/topic/performance/power/power-details): in "rare", job per 10 minuti nelle 24 ore e rete indicata come "Disabled"; in "restricted", una volta al giorno.
- Per questo: periodo di 6–12 ore, idempotenza, sync anche a ogni apertura dell'app.
- Non chiedere l'esenzione batteria per default, perché Google Play la limita.

**Plugin esistenti**
- Non ho trovato un plugin ufficiale né uno maturo per WorkManager. La richiesta è la [issue tauri #14530](https://github.com/tauri-apps/tauri/issues/14530).
- [tauri-plugin-background-service](https://docs.rs/crate/tauri-plugin-background-service/latest/source/README.md) usa un foreground service con notifica persistente, e il tipo `dataSync` ha un tetto di 6 ore su Android 15. È sproporzionato per un download giornaliero.

**Soluzione:** plugin locale Kotlin ([guida](https://v2.tauri.app/develop/plugins/develop-mobile/)) + Worker + JNI.
```kotlin
// build.gradle.kts: implementation("androidx.work:work-runtime-ktx:2.12.0")
class SyncWorker(ctx: Context, p: WorkerParameters) : CoroutineWorker(ctx, p) {
  override suspend fun doWork() = withContext(Dispatchers.IO) {
    when (Native.runSync(applicationContext, applicationContext.filesDir.absolutePath)) {
      0 -> Result.success()
      1 -> Result.retry()      // errore di rete
      else -> Result.failure() // credenziali: niente retry
    }
  }
}
object Native {
  init { System.loadLibrary("app_lib") }
  external fun runSync(ctx: Context, dir: String): Int
}
@TauriPlugin
class SyncPlugin(private val activity: Activity) : Plugin(activity) {
  override fun load(webView: WebView) {
    val req = PeriodicWorkRequestBuilder<SyncWorker>(6, TimeUnit.HOURS)
      .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
      .build()
    WorkManager.getInstance(activity)
      .enqueueUniquePeriodicWork("ricevute", ExistingPeriodicWorkPolicy.KEEP, req)
  }
}
```
```rust
// jni 0.21 (stile della guida Tauri; la 0.22 ha API diverse). Package di esempio it.example.alloggiati
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_it_example_alloggiati_Native_runSync(
    mut env: jni::JNIEnv, _this: jni::objects::JObject,
    ctx: jni::objects::JObject, dir: jni::objects::JString,
) -> jni::sys::jint {
    // 1) init TLS con env+ctx  2) runtime tokio current_thread  3) core::sync(dir)
    // catch_unwind: nessun panic oltre il confine FFI
}
```

**Trappole nel processo headless** (senza Activity non c'è `AppHandle`):
- reqwest 0.13 usa di default [rustls-platform-verifier](https://github.com/seanmonstar/reqwest/blob/master/CHANGELOG.md), che su Android [richiede l'init](https://github.com/rustls/rustls-platform-verifier) con il Context prima di usare la rete, più l'artefatto Maven (e regola ProGuard).
- Per i segreti, [android-native-keyring-store](https://docs.rs/crate/android-native-keyring-store/latest/source/README.md) offre `Store::new_with_context` proprio per l'uso headless.
- La UI e il worker devono usare la **stessa directory dati**, passata esplicitamente.
- La notifica dal worker conviene crearla in Kotlin (`NotificationCompat`) a partire dal risultato di Rust.

### 4. iOS

- [`BGAppRefreshTask`](https://developer.apple.com/tutorials/data/documentation/uikit/using-background-tasks-to-update-your-app.json): `earliestBeginDate` è solo un limite inferiore, l'orario non è garantito e il sistema può interrompere il task. Circa 30 secondi di tempo (dato da documentazione di plugin e conoscenza comune, non da pagina Apple).
- [Una sola richiesta di refresh pendente](https://developer.apple.com/tutorials/data/documentation/backgroundtasks/bgtaskscheduler/submit(_:).json) (10 di processing). La pagina segnala `submit(_:)` come deprecato da iOS 27, in favore di `submitTaskRequest`.
- Gli handler vanno registrati **prima della fine del launch**. Il `load(webview:)` di un plugin Tauri è probabilmente troppo tardi (deduzione mia): serve un prototipo.
- Se l'utente forza la chiusura, i task non ripartono.
- Info.plist: `BGTaskSchedulerPermittedIdentifiers` e `UIBackgroundModes=fetch`.
- Il Keychain deve essere accessibile a schermo bloccato (`AfterFirstUnlock`).

```swift
BGTaskScheduler.shared.register(forTaskWithIdentifier: "it.example.alloggiati.refresh", using: nil) { task in
  scheduleNext()
  task.expirationHandler = { alloggiati_cancel() }   // FFI Rust
  DispatchQueue.global().async { task.setTaskCompleted(success: alloggiati_sync() == 0) }
}
```
Lato Rust: `#[unsafe(no_mangle)] pub extern "C" fn alloggiati_sync() -> i32`, dichiarata in Swift con `@_silgen_name`.

Su iOS promettere solo "scarica quando apri l'app, e quando iOS lo consente".

### 5. Notifiche

**[tauri-plugin-notification](https://v2.tauri.app/plugin/notification/)**
- Canali solo Android, da creare prima dell'uso. Azioni solo mobile.
- Su [desktop](https://raw.githubusercontent.com/tauri-apps/plugins-workspace/v2/plugins/notification/src/desktop.rs) la programmazione è **ignorata** e il permesso risulta sempre concesso.
- Su Windows funziona correttamente solo con l'app installata.
- Su mobile [`Schedule`](https://raw.githubusercontent.com/tauri-apps/plugins-workspace/v2/plugins/notification/src/models.rs) ha le varianti `At{date,repeating,allow_while_idle}`, `Interval{..}` e `Every{..}`.
- Su [Android](https://raw.githubusercontent.com/tauri-apps/plugins-workspace/v2/plugins/notification/android/src/main/java/TauriNotificationManager.kt) usa AlarmManager, ripiega su allarmi inesatti e ripristina dopo il riavvio.
- [Android 13+](https://developer.android.com/develop/ui/views/notifications/notification-permission): `POST_NOTIFICATIONS`, notifiche spente di default per le nuove installazioni.
- [Android 14+](https://developer.android.com/about/versions/14/changes/schedule-exact-alarms): `SCHEDULE_EXACT_ALARM` negato di default. Non richiederlo.
- iOS: limite di [64 notifiche locali pendenti](https://developer.apple.com/forums/thread/811171).

```rust
use tauri_plugin_notification::{NotificationExt, PermissionState, Schedule};
if app.notification().permission_state()? != PermissionState::Granted {
    app.notification().request_permission()?;
}
app.notification().builder().title("Alloggiati").body("Ricevuta del 28/12 scaricata").show()?;
#[cfg(mobile)]
app.notification().builder().id(1001)
    .title("Ricevute non aggiornate").body("Apri l'app entro pochi giorni per non perderle")
    .schedule(Schedule::At { date, repeating: false, allow_while_idle: true })
    .show()?;
```

**notify-rust** serve per il binario CLI senza Tauri. Su [macOS](https://docs.rs/crate/notify-rust/4.19.1/source/README.md) il backend di default è deprecato da Apple ma funziona senza bundle; `preview-macos-un` richiede il bundle.

**Push remote: confermato, serve un mittente sotto controllo.** FCM e APNs richiedono un server o servizio che conosca il token del dispositivo e custodisca le chiavi. Le chiavi non vanno incluse nell'app. Senza backend proprio restano le notifiche locali, più i canali di terzi qui sotto. Il plugin ufficiale non copre le push; il plugin di Choochmeque [sì](https://github.com/Choochmeque/tauri-plugin-notifications), ma serve comunque il mittente.

**Notifiche utili**

| Evento | Come |
|---|---|
| Ricevuta scaricata | Locale immediata, riepilogo unico, disattivabile |
| Login fallito / WSKEY non valida | Alta priorità, una sola volta. Sospendere il sync fino all'aggiornamento |
| "Invia le schedine entro 24h (6h se soggiorno breve)" | Programmata all'inserimento di un arrivo non inviato, annullata dopo l'invio |
| Ricevuta mancante in un giorno con invii | Confronto tra registro invii locale e PDF. Gli invii fatti dal portale non sono noti all'app |
| Ricevuta in uscita dalla finestra di 30 giorni | Critica, ad esempio a 25 giorni |
| "Uomo morto" (mobile) | A ogni sync riuscito riprogrammare un avviso a +7 giorni. Scatta anche se il background non gira più |

Su desktop i promemoria programmati li gestisce il processo in tray, con persistenza propria.

**Senza server proprio** (utili come avviso dal PC in ufficio al telefono; partono solo se il dispositivo che li invia è acceso)

| Canale | Note |
|---|---|
| Email SMTP ([lettre](https://docs.rs/lettre/0.11.27/lettre/)) | Può allegare il PDF. Gmail vuole 2FA e app password. Outlook.com sta [eliminando Basic auth](https://support.microsoft.com/en-us/office/f4202ebf-89c6-4a8a-bec3-3d60cf7deaef), quindi serve OAuth2. L'utente deve configurare l'SMTP |
| [Telegram Bot API](https://core.telegram.org/bots/api) | HTTPS con reqwest (`sendMessage`, `sendDocument`), teloxide non necessario. Ogni utente crea il proprio bot (BotFather), avvia la chat e inserisce token e chat_id |
| [ntfy.sh](https://docs.ntfy.sh/publish/) | Il più semplice: un POST. Il topic equivale a una password, quindi generarlo casuale. Limiti: 250 messaggi/giorno, cache 12 ore. L'utente installa l'app ntfy |

```rust
client.post(format!("https://ntfy.sh/{topic}"))
    .header("Title", "Alloggiati").body("Ricevuta scaricata").send().await?;

let mail = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)?
    .credentials((user, app_password).into()).build();
mail.send(message).await?;
```
lettre, feature (senza default): `builder, smtp-transport, tokio1, tokio1-rustls, rustls, aws-lc-rs, rustls-platform-verifier`.

Privacy: nei canali di terzi mandare solo testi generici (mai nomi, documenti o credenziali), disattivati di default.

## Raccomandazione
Mettere tutta la logica in un crate `core` senza Tauri, con un `sync()` idempotente che recupera ogni ricevuta mancante degli ultimi 30 giorni (oggi escluso). Così la precisione dello scheduler diventa irrilevante.

1. **Desktop (MVP):** Tauri 2 in tray, autostart, single-instance, tick ogni 15 minuti che controlla se il sync è dovuto. In fase 2, opzionale, il job di sistema con `--sync` (Task Scheduler via XML, LaunchAgent, systemd user timer).
2. **Android:** plugin locale Kotlin con WorkManager 2.12.0 (periodo 6-12 ore, rete richiesta) e Worker che chiama Rust via JNI. Niente foreground service e niente allarmi esatti. Prototipare subito il percorso headless (TLS, keystore, directory dati).
3. **iOS:** BGAppRefreshTask solo come best effort, più sync all'apertura e notifica locale "uomo morto". Prototipare presto la registrazione dell'handler prima della fine del launch.
4. **Notifiche:** tauri-plugin-notification per quelle locali, nessun FCM/APNs senza backend. Canali remoti opzionali e disattivati di default: ntfy per primo, poi email e Telegram.
5. **Credenziali:** su errore di autenticazione fermare i retry e avvisare. Non scrivere nel codice una scadenza password di 90 giorni.

## Incertezze
- La frequenza di scadenza della password di Alloggiati Web non è verificata: manuale e FAQ letti non la indicano, e i 3 mesi / 90 giorni vengono solo da siti terzi discordanti.
- Non è documentato (nel manuale WS letto) quale esito o codice errore restituisca Ricevuta per un giorno senza invii, né a che ora diventi disponibile la ricevuta del giorno precedente. Va verificato con un account reale da parte dell'utente.
- Il manuale WS è la Rev. 01 del 24/01/2022 e le FAQ sono del 2023, della Questura di Siena: non ho controllato il WSDL attuale né eventuali revisioni successive. La durata del token (1 ora) è dedotta dall'esempio.
- Il termine 24h/6h viene dal manuale utente e dalle FAQ; non ho verificato il testo vigente dell'art. 109 TULPS su Normattiva.
- iOS: che il load() di un plugin Tauri sia troppo tardi per registrare BGTaskScheduler è una mia deduzione, e non ho trovato una fonte specifica su come farlo in Tauri 2. I circa 30 secondi di esecuzione non sono confermati da una pagina Apple.
- Il limite di 64 notifiche locali pendenti su iOS viene dai forum Apple, non da una pagina di riferimento; le fonti divergono su quali vengano mantenute.
- Gli snippet Rust, Kotlin e Swift non sono stati compilati né testati. In particolare vanno verificate la compatibilità tra la versione di jni usata e quella richiesta da rustls-platform-verifier (la 0.22 ha API diverse da quelle della guida Tauri) e la firma del metodo builder .schedule() del plugin di notifiche.
- Non è verificato che il plugin di notifiche registri il receiver di boot nel manifest (il codice di ripristino esiste).
- Il comportamento di tokio-cron-scheduler dopo la sospensione del computer non è verificato. Su macOS recenti un thread dei forum segnala differenze con launchd e dark wake (aneddotico).
- Non ho verificato su pagine Apple/Microsoft i comandi launchctl bootstrap/bootout e il requisito di enable-linger di systemd: sono conoscenza consolidata, non controllata in questa ricerca.
- Non ho verificato i limiti di dimensione di Telegram sendDocument né lo stato ufficiale Google delle app password nel 2026 (fonti terze).
