# Riga di comando

Il comando `alloggiati` è per chi vuole automatizzare lo scaricamento delle ricevute o fare controlli dal terminale. **Non invia schedine**: per quello serve l'app.

## Ottenerlo

Non è tra i file da scaricare: si compila dai sorgenti, con Rust 1.95 o successivo.

```sh
git clone https://github.com/inalto/alloggiati.git
cd alloggiati
cargo build --release -p alloggiati-cli
```

Il programma è `target/release/alloggiati` (su Windows `alloggiati.exe`). Gli esempi qui sotto suppongono che sia nel `PATH`.

## Cominciare

1. Aggiungi l'account. Password e WSKEY vengono chieste senza mostrarle.

   ```sh
   alloggiati accounts add BA000001
   ```

2. Prova l'accesso.

   ```sh
   alloggiati login-check
   ```

3. Scarica le ricevute mancanti.

   ```sh
   alloggiati sync
   ```

Se sullo stesso computer usi già l'app, i passi 1 e 2 non servono: archivio, ricevute e portachiavi sono gli stessi.

## Comandi

| Comando | Che cosa fa |
|---|---|
| `alloggiati sync` | Scarica le ricevute mancanti degli ultimi 30 giorni, per tutti gli account. Con `--notify` mostra le notifiche del sistema |
| `alloggiati login-check [account]` | Verifica le credenziali salvate, di uno o di tutti gli account |
| `alloggiati accounts list` | Elenca gli account |
| `alloggiati accounts add <utente>` | Aggiunge un account, o ne aggiorna le credenziali. Opzioni: `--label`, `--kind singola` o `appartamenti`, `--apartment` |
| `alloggiati accounts remove <account>` | Elimina account, arrivi e credenziali; i PDF restano. Con `--yes` non chiede conferma |
| `alloggiati tables search <testo>` | Cerca comuni e stati nelle tabelle ufficiali. Opzioni: `--kind comune` o `stato`, `--valid-on`, `--limit` |
| `alloggiati record check <file>` | Controlla un file di schedine da 168 caratteri, senza inviare nulla |
| `alloggiati scan <foto>` | Legge un documento e stampa i dati in JSON. Opzioni: `--guest`, `--download-models`, `--models-dir`, `--ollama` |

Ogni comando ha `--help`.

`scan` stampa **dati personali**: attenzione a dove finisce l'output. Con `--ollama`, o se Ollama è attivo nelle impostazioni dell'app, la foto va anche all'indirizzo configurato.

Anche `sync` applica le impostazioni dell'app: se la cancellazione automatica è attiva, dopo le ricevute elimina i dati degli ospiti che non servono più.

## Pianificare lo scaricamento

Basta un'esecuzione al giorno, per esempio alle 10. Usa lo stesso utente del sistema con cui hai aggiunto l'account, perché il portachiavi è il suo.

**Windows**: Utilità di pianificazione, **Crea attività di base**, ogni giorno, **Avvio programma**, percorso di `alloggiati.exe` e argomento `sync --notify`.

**Linux e macOS**, con `crontab -e`:

```
0 10 * * * /percorso/di/alloggiati sync
```

Su Linux il portachiavi può non essere accessibile fuori dalla sessione grafica: prova prima l'attività a mano.

## Codici di uscita

| Codice | Significato |
|---|---|
| 0 | Tutto a posto |
| 1 | Non riuscito o incompleto: si può riprovare |
| 2 | Credenziali mancanti o rifiutate: correggile prima di riprovare |
| 64 | Argomenti non validi |

Con il codice 2 non riprovare in ciclo: esegui di nuovo `alloggiati accounts add <utente>`.

## Cartella dei dati

Si cambia con `--data-dir`. Quella predefinita è la stessa dell'app:

- Windows: `%APPDATA%\it.inalto.alloggiati`
- macOS: `~/Library/Application Support/it.inalto.alloggiati`
- Linux: `~/.local/share/it.inalto.alloggiati`

## Senza terminale

`accounts add` può leggere i segreti dalle variabili `ALLOGGIATI_PASSWORD` e `ALLOGGIATI_WSKEY`. Usale solo per quel comando e non lasciarle scritte in script o file.
