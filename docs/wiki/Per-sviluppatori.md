# Per sviluppatori

L'app è scritta in Rust e Svelte 5, con Tauri 2. Questa pagina è un punto di partenza: i dettagli sono nel [README del progetto](https://github.com/inalto/alloggiati/blob/master/README.md) e nel [README dell'app](https://github.com/inalto/alloggiati/blob/master/apps/alloggiati/README.md).

## Regole da rispettare

- **Mai usare il servizio reale per le prove.** Un invio di prova è una comunicazione vera alla Polizia. I test usano un server finto locale.
- **Mai dati personali reali** in test, schermate, segnalazioni o commit.
- **Mai ripetere un invio in automatico** se l'esito è incerto.
- **Mai credenziali su disco o nei log**: solo nel portachiavi.

## Struttura

| Percorso | Contenuto |
|---|---|
| `crates/alloggiati-domain` | Schedina, tracciato, validazione, tabelle ufficiali |
| `crates/alloggiati-api` | Client SOAP |
| `crates/alloggiati-http` | Client HTTPS comune |
| `crates/alloggiati-docscan` | Lettura documenti: MRZ, codice fiscale, OCR |
| `crates/alloggiati-store` | Archivio SQLite, PDF, portachiavi |
| `crates/alloggiati-app` | Casi d'uso: accesso, invio, ricevute, promemoria |
| `crates/alloggiati-cli` | Il comando `alloggiati` |
| `apps/alloggiati` | L'app: interfaccia in `src/`, parte Tauri in `src-tauri/` |
| `docs/` | Progetto, ricerca sul servizio e sorgenti di questo wiki |

`apps/alloggiati/src-tauri` è un workspace Cargo separato, con un proprio `Cargo.lock`.

## Provare l'interfaccia senza Rust

Serve solo Node. L'app gira nel browser con dati finti.

```sh
cd apps/alloggiati
npm install
npm run dev:mock
```

Poi apri <http://localhost:1420>.

## Compilare l'app

Servono Rust 1.95 o successivo, Node, i [prerequisiti di Tauri](https://v2.tauri.app/start/prerequisites/) e `tauri-cli` 2 (`cargo install tauri-cli --locked`). Da `apps/alloggiati`:

```sh
cargo tauri dev
cargo tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

Il secondo comando crea gli installatori senza la chiave di firma degli aggiornamenti. Su Windows va dato da Git Bash.

`cargo tauri dev` usa archivio e portachiavi veri. Per separare l'archivio:

```sh
cargo tauri dev --config '{"identifier":"it.inalto.alloggiati.prova"}'
```

Le credenziali restano comunque nella stessa voce del portachiavi.

Per Android e iOS segui il README dell'app.

## Controlli prima di una proposta

Dalla radice:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Da `apps/alloggiati`:

```sh
npm run build
npm test
```

Da `apps/alloggiati/src-tauri`, dopo `npm run build`:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Sono gli stessi controlli eseguiti da GitHub a ogni push su `master` e a ogni pull request.

## Schermate

`npm run screenshots`, da `apps/alloggiati`, rifà le immagini in `docs/screenshots` con dati finti. Serve Microsoft Edge.

## Rilasci

Un tag `vX.Y.Z`, uguale alla versione in `src-tauri/tauri.conf.json`, avvia la compilazione per tutti i sistemi e pubblica la release. Le chiavi di firma non sono nel repository.

## Contribuire

1. Per un'idea o un errore apri una [segnalazione](https://github.com/inalto/alloggiati/issues).
2. Per una modifica crea un fork, lavora su un ramo e apri una pull request verso `master`.
3. Aggiungi un test per ogni comportamento nuovo o corretto.

Il progetto è software libero con licenza GNU GPL, versione 3 o successiva (GPL-3.0-or-later): il testo è nel file `LICENSE` del repository.
