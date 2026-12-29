# Alloggiati

Strumenti per gestori di strutture ricettive che comunicano gli ospiti ad [Alloggiati Web](https://alloggiatiweb.poliziadistato.it) (Polizia di Stato) tramite il web service SOAP ufficiale. Progetto indipendente, non affiliato alla Polizia di Stato.

- Compone e controlla le schedine (tracciato da 168 caratteri), poi le invia: prima `Test`, poi `Send`.
- Scarica le ricevute PDF degli ultimi 30 giorni.
- Legge i documenti da una foto, sul computer e senza servizi cloud.

**Stato**: sono pronti le librerie e la riga di comando. L'app grafica (Tauri 2, prevista in `apps/alloggiati`) non c'è ancora, e dalla riga di comando non si inviano schedine. Finora le prove usano solo un servizio finto locale: nulla è stato verificato contro quello reale.

## Struttura

| Percorso | Contenuto |
|---|---|
| `crates/alloggiati-domain` | schedina, tracciato, validazione, tabelle ufficiali |
| `crates/alloggiati-api` | client SOAP |
| `crates/alloggiati-docscan` | lettura documenti: MRZ, codice fiscale, OCR |
| `crates/alloggiati-store` | archivio SQLite, PDF, portachiavi di sistema |
| `crates/alloggiati-app` | casi d'uso: accesso, invio, ricevute, promemoria |
| `crates/alloggiati-cli` | il comando `alloggiati` |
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

I dati stanno nella stessa cartella che userà l'app desktop, modificabile con `--data-dir`:

- Windows: `%APPDATA%\it.inalto.alloggiati`
- macOS: `~/Library/Application Support/it.inalto.alloggiati`
- Linux: `~/.local/share/it.inalto.alloggiati`

## Avvertenze

**WSKEY**
- Si genera dal portale, al massimo una al giorno, e va rigenerata a ogni cambio di password. Dopo averlo fatto, ripeti `accounts add`.
- Insieme a utente e password permette di inviare schedine a tuo nome: non metterla in file, script o repository.
- Password e WSKEY sono salvate solo nel portachiavi di sistema. Se il servizio le rifiuta, la sincronizzazione si sospende finché non le correggi.

**Dati personali**
- Le foto dei documenti non vengono mai salvate. Con Ollama attivo la foto va all'indirizzo configurato: tienilo sul tuo computer.
- L'archivio locale contiene i dati degli ospiti e non è cifrato: proteggi il computer, per esempio con la cifratura del disco. Dopo il download della ricevuta i dati vengono cancellati (impostazione predefinita).
- `scan` stampa dati personali: attenzione a dove finisce l'output.
- Le notifiche ntfy, se attivate, contengono solo testi generici.
- Conserva le ricevute per 5 anni. Il servizio le offre per 30 giorni, quindi esegui `sync` con regolarità.

**Invii**
- Dopo un invio dall'esito incerto non si riprova mai in automatico: controlla "Analisi Invii" sul portale.
