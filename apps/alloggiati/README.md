# App Alloggiati (Tauri 2)

Interfaccia per computer e telefono sopra `crates/alloggiati-app`. Svelte 5 + TypeScript in `src/`, Rust in `src-tauri/`.

## Comandi

Da questa cartella. Servono Node, Rust e `tauri-cli` 2.

```sh
npm install
npm run dev:mock        # solo interfaccia nel browser, con dati finti: http://localhost:1420
npm test                # funzioni pure (date, schedina, lettura)
npm run build           # controllo dei tipi e build in dist/
cargo tauri dev         # app vera
cargo tauri build       # installatori
```

In `src-tauri/`: `cargo test` e `cargo clippy --all-targets -- -D warnings`. Serve `dist/`, quindi prima `npm run build`.

`cargo tauri dev` usa l'archivio e il portachiavi veri. Per provare con dati separati:

```sh
cargo tauri dev --config '{"identifier":"it.inalto.alloggiati.prova"}'
```

Le credenziali restano comunque nella voce `it.inalto.alloggiati` del portachiavi.

## Scelte

- **Workspace separato.** `src-tauri/Cargo.toml` ha un proprio `[workspace]` vuoto e la radice esclude `apps`. Così `cargo test --workspace` dalla radice non compila la WebView, e `cargo tauri` usa il proprio `target/`. I crate del core sono dipendenze `path`; i due `Cargo.lock` vanno aggiornati entrambi, e `[profile.release]` è ripetuto.
- **Stessi dati della riga di comando.** `app_data_dir()` è la cartella dati dell'utente più l'identificatore, come nel CLI. Due test controllano identificatore e percorso Windows.
- **Avvio incompleto.** Se archivio o portachiavi non si aprono l'app parte lo stesso: `appInfo().startupError` e ogni comando riportano il motivo.
- **ntfy** lo gestisce `App`, secondo le impostazioni; qui c'è solo la notifica di sistema.
- **Permessi della finestra.** Solo ascolto degli eventi e comandi di `src-tauri/src/commands`. File, cartelle, notifiche e avvio automatico passano da Rust, e i percorsi dei PDF vengono dall'archivio.
- **HTTPS su Android.** I client nascono da `crates/alloggiati-http`, che lì usa le autorità di Mozilla incorporate. Non serve inizializzare `rustls-platform-verifier`, né il suo componente Gradle. In cambio l'elenco si aggiorna solo con l'app.

## Interfaccia

- `src/checkin/`: la procedura di arrivo. `model.svelte.ts` tiene i dati, il salvataggio automatico e l'invio; un componente per passo.
- `src/views/`: le altre schermate. `src/components/`: campi e pezzi comuni. `src/lib/`: stato, navigazione, API.
- La navigazione usa la cronologia della WebView, così il tasto Indietro di Android funziona. Durante un invio è bloccata.
- I campi letti dalla foto e non ancora controllati bloccano l'invio. La bozza nell'archivio non li prevede: i loro nomi, mai i valori, stanno in `localStorage` (`src/checkin/checks.ts`).
- Rifare la foto svuota i campi che non trova, salvo quelli scritti a mano: potrebbe essere il documento di un'altra persona. "Fotografa l'altro lato" invece completa i dati, e segnala quelli in contrasto.
- Le foto per il confronto stanno solo in memoria, in `model.photos`, e spariscono alla chiusura dell'arrivo.
- "Ho controllato" compare solo dopo che ogni campo incerto è passato sullo schermo.
- Dopo un errore di invio decide lo stato salvato nell'archivio: se l'arrivo non è più una bozza si apre il suo esito, mai un nuovo invio.
- Sul telefono i PDF si vedono con `pdfjs-dist`, caricato solo quando serve.
- Schermate di esempio, con dati finti, in `docs/screenshots/`: fatte a mano, precedono le ultime modifiche a lettura, riepilogo ed elenco arrivi.

## Per chi scrive l'interfaccia

- Tutto passa da `src/lib/api.ts`; gli errori sono sempre `UiError` (`{ kind, message, issues }`), con testo italiano già pronto.
- La CSP vieta gli stili in linea: niente attributi `style="..."` nel markup. Classi e direttive `style:` vanno bene. `cargo tauri dev` è più permissivo: provare anche con `cargo tauri build --debug --no-bundle`.
- Foto: `<input type="file" accept="image/*" capture="environment">`, poi `preparePhoto(file)`, `discardCaptures()` (anche se lo scatto viene annullato) e `scanDocument(foto)`. L'anteprima si fa dalla foto preparata, mai dal file: su Android viene eliminato.
- "Oggi" è `appInfo().today`, non l'ora del dispositivo.
- Sul telefono chiamare `runDueTasks()` all'avvio e su `visibilitychange` quando la pagina torna visibile.
- `openReceipt`, `openReceiptsDir`, `pickReceiptsDir` (che salva la scelta: `saveSettings` ignora `receiptsDir`) e `setAutostart(true)` esistono solo sul computer.

## Computer

- Chiudere la finestra la nasconde nell'area di notifica; si esce da "Esci" nel menu dell'icona. Senza icona (alcuni Linux) la chiusura esce davvero.
- Le attività periodiche partono 20 secondi dopo l'avvio e poi ogni 15 minuti.
- L'avvio automatico usa `--hidden`. Attivarlo solo dall'app installata: registra il percorso dell'eseguibile in uso.
- Su Windows le notifiche funzionano correttamente solo con l'app installata.

## Android (da fare)

Il codice compila per `aarch64-linux-android`, ma non è mai stato eseguito su un telefono. Dopo `cargo tauri android init` (con `JAVA_HOME`, `ANDROID_HOME` e `NDK_HOME`):

1. Rigenerare le icone: `cargo tauri icon src-tauri/icons/app-icon.svg`.
2. In `gen/android/app/src/main/AndroidManifest.xml`, prima di `<application>`:

   ```xml
   <uses-permission android:name="android.permission.INTERNET" />
   <uses-permission android:name="android.permission.CAMERA" />
   <uses-permission android:name="android.permission.POST_NOTIFICATIONS" />
   <uses-feature android:name="android.hardware.camera" android:required="false" />
   ```

   `INTERNET` di solito c'è già e `POST_NOTIFICATIONS` arriva dal plugin: controllare i doppioni.
3. Escludere l'archivio, che contiene i dati degli ospiti, dai backup. Su `<application>`:

   ```xml
   android:allowBackup="false"
   android:dataExtractionRules="@xml/data_extraction_rules"
   ```

   Da Android 12 `allowBackup` non ferma il trasferimento verso un telefono nuovo: serve anche `gen/android/app/src/main/res/xml/data_extraction_rules.xml`:

   ```xml
   <?xml version="1.0" encoding="utf-8"?>
   <data-extraction-rules>
     <cloud-backup>
       <exclude domain="root" />
       <exclude domain="file" />
       <exclude domain="database" />
       <exclude domain="sharedpref" />
       <exclude domain="external" />
     </cloud-backup>
     <device-transfer>
       <exclude domain="root" />
       <exclude domain="file" />
       <exclude domain="database" />
       <exclude domain="sharedpref" />
       <exclude domain="external" />
     </device-transfer>
   </data-extraction-rules>
   ```

4. Aggiungere `gen/android` a git: rigenerandola si perderebbero in silenzio le modifiche ai punti 2 e 3.
5. Da provare per primi su un telefono:
   - portachiavi, richiesta delle notifiche, prima chiamata HTTPS;
   - foto: dopo uno scatto, dopo uno scatto annullato e dopo aver chiuso l'app a metà e averla riaperta, `adb shell ls /sdcard/Android/data/it.inalto.alloggiati/files/Pictures` non deve elencare file `JPEG_*.jpg`;
   - tastiera aperta: il campo e i suggerimenti dei luoghi restano visibili.

## macOS e iOS

Su un Mac `cargo tauri build --debug` crea `Alloggiati.app` e il `.dmg`; via ssh serve `CI=true`, altrimenti il `.dmg` fallisce.

iOS: il codice Rust compila per simulatore e dispositivo, ma l'app completa non è mai stata costruita né eseguita. Dopo `cargo tauri ios init`:

1. Il permesso fotocamera arriva da `src-tauri/Info.ios.plist`, che Tauri unisce da solo.
2. All'avvio l'app esclude la cartella dei dati dai backup (`exclude_from_backup` in `src-tauri/src/backend.rs`): compila, mai eseguito.
3. Per un iPhone vero servono Team ID e firma (`APPLE_DEVELOPMENT_TEAM`).

L'icona sorgente è `src-tauri/icons/app-icon.svg`.
