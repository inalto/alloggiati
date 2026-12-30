# Alloggiati

Strumenti per gestori di strutture ricettive che comunicano gli ospiti ad [Alloggiati Web](https://alloggiatiweb.poliziadistato.it) (Polizia di Stato) tramite il web service SOAP ufficiale. Progetto indipendente, non affiliato alla Polizia di Stato.

- Compone e controlla le schedine (tracciato da 168 caratteri), poi le invia: prima `Test`, poi `Send`.
- Scarica le ricevute PDF degli ultimi 30 giorni.
- Legge i documenti da una foto, sul computer e senza servizi cloud.

**Stato**: sono pronti le librerie, la riga di comando e l'app (Tauri 2, in `apps/alloggiati`), provata finora solo su Windows. Dalla riga di comando non si inviano schedine. Finora le prove usano solo un servizio finto locale: nulla è stato verificato contro quello reale.

## Struttura

| Percorso | Contenuto |
|---|---|
| `crates/alloggiati-domain` | schedina, tracciato, validazione, tabelle ufficiali |
| `crates/alloggiati-api` | client SOAP |
| `crates/alloggiati-http` | client HTTPS comune, con i certificati per Android |
| `crates/alloggiati-docscan` | lettura documenti: MRZ, codice fiscale, OCR |
| `crates/alloggiati-store` | archivio SQLite, PDF, portachiavi di sistema |
| `crates/alloggiati-app` | casi d'uso: accesso, invio, ricevute, promemoria |
| `crates/alloggiati-cli` | il comando `alloggiati` |
| `apps/alloggiati` | app per computer e telefono, con un proprio workspace Cargo: vedi il suo README |
| `docs/` | design e ricerca sul servizio |
| `scarica_ricevute.py` | script Python autonomo per le sole ricevute |

## Compilare e provare

Serve Rust 1.95 o successivo.

```sh
cargo build --release -p alloggiati-cli     # target/release/alloggiati
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

I test non contattano il servizio reale e non usano il portachiavi. Per compilare senza notifiche desktop: `--no-default-features`.

## Riga di comando

```sh
alloggiati accounts add BA000001      # chiede password e WSKEY senza mostrarle
alloggiati login-check
alloggiati sync                       # ricevute mancanti di tutti gli account
alloggiati tables search roma
alloggiati record check schedine.txt  # controllo locale, non invia nulla
alloggiati scan foto.jpg --download-models
```

Dai sorgenti: `cargo run -p alloggiati-cli -- <comando>`. Ogni comando ha `--help`.

`accounts add` su un utente già presente ne aggiorna le credenziali. Senza terminale si possono usare le variabili `ALLOGGIATI_PASSWORD` e `ALLOGGIATI_WSKEY`.

| Codice di uscita | Significato |
|---|---|
| 0 | tutto a posto |
| 1 | non riuscito o incompleto: si può riprovare |
| 2 | credenziali mancanti o rifiutate: vanno corrette prima di riprovare |
| 64 | argomenti non validi |

I dati stanno nella stessa cartella dell'app desktop, modificabile con `--data-dir`:

- Windows: `%APPDATA%\it.inalto.alloggiati`
- macOS: `~/Library/Application Support/it.inalto.alloggiati`
- Linux: `~/.local/share/it.inalto.alloggiati`

## App per computer e telefono

In `apps/alloggiati`: Tauri 2, con interfaccia Svelte. Servono anche Node e `tauri-cli` 2 (`cargo install tauri-cli --locked`). I comandi partono da quella cartella.

```sh
npm install
npm run dev:mock     # solo interfaccia nel browser, con dati finti: http://localhost:1420
cargo tauri dev      # app vera, con archivio e portachiavi veri
npm run build        # controllo dei tipi e interfaccia in dist/
cargo tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'    # programma e installatori per il sistema in uso
```

Gli installatori pubblicati si costruiscono con `cargo tauri build` senza opzioni, che richiede la nostra chiave di firma: vedi "Rilasci e aggiornamenti" in [`apps/alloggiati/README.md`](apps/alloggiati/README.md#rilasci-e-aggiornamenti). Su Windows il comando qui sopra va dato da Git Bash.

| Sistema | Preparazione | Compilazione |
|---|---|---|
| Windows, macOS, Linux | [prerequisiti di Tauri](https://v2.tauri.app/start/prerequisites/) | `cargo tauri build`, con l'opzione qui sopra se non si ha la chiave |
| Android | SDK e NDK, `JAVA_HOME`, `ANDROID_HOME`, `NDK_HOME`, poi `cargo tauri android init` | `cargo tauri android build --apk` |
| iOS | un Mac con Xcode, poi `cargo tauri ios init` | `cargo tauri ios build` |

Android e iOS non sono ancora stati provati su un dispositivo. Prima di usarli con dati veri servono le modifiche a manifest e backup descritte in [`apps/alloggiati/README.md`](apps/alloggiati/README.md), dove si trovano anche le scelte di progetto.

## Avvertenze

**WSKEY**
- Si genera dal portale, al massimo una al giorno, e va rigenerata a ogni cambio di password. Dopo averlo fatto, ripeti `accounts add`.
- Insieme a utente e password permette di inviare schedine a tuo nome: non metterla in file, script o repository.
- Password e WSKEY sono salvate solo nel portachiavi di sistema. Se il servizio le rifiuta, la sincronizzazione si sospende finché non le correggi.

**Dati personali**
- Le foto dei documenti non vengono conservate. Su Android la fotocamera ne scrive una copia temporanea nella cartella privata dell'app, eliminata appena la foto è in memoria e di nuovo all'avvio.
- Con Ollama attivo la foto va all'indirizzo configurato: tienilo sul tuo computer. I modelli cloud di Ollama sono rifiutati.
- L'archivio locale contiene i dati degli ospiti e non è cifrato: proteggi il computer, per esempio con la cifratura del disco. Con l'impostazione predefinita i dati vengono cancellati dopo il download della ricevuta, o 7 giorni dopo la data di arrivo se l'arrivo non è mai stato inviato. Quelli con esito incerto restano finché non lo chiarisci.
- `scan` stampa dati personali: attenzione a dove finisce l'output.
- Le notifiche ntfy, se attivate, contengono solo testi generici.
- Conserva le ricevute per 5 anni. Il servizio le offre per 30 giorni, quindi esegui `sync` con regolarità.

**Invii**
- Dopo un invio dall'esito incerto non si riprova mai in automatico: controlla "Analisi Invii" sul portale.

## Licenza

© 2026 Martini Multimedia s.a.s. Software libero distribuito con licenza GNU General Public License, versione 3 o successiva (GPL-3.0-or-later): vedi [LICENSE](LICENSE). Viene fornito senza alcuna garanzia.

I modelli OCR scaricati dall'app (ocrs-models di Robert Knight) sono distribuiti con licenza CC BY-SA 4.0.
