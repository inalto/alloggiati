# Privacy e sicurezza

In breve: **i dati degli ospiti vanno solo al portale Alloggiati Web**, quando premi **Verifica** o **Invia**. L'unica eccezione è Ollama, una funzione avanzata spenta in partenza: se la attivi, le foto dei documenti vanno al computer che indichi. Non esiste un server di Alloggiati o di Martini Multimedia che li riceva.

## Che cosa resta sul dispositivo

| Dato | Dove | Per quanto |
|---|---|---|
| Password e WSKEY | Portachiavi del sistema | Finché non elimini l'account |
| Dati degli ospiti | Archivio locale dell'app | Vedi "Cancellazione" più sotto |
| Ricevute PDF | Cartella delle ricevute | Finché non le cancelli tu |
| Foto dei documenti | Solo in memoria | Finché l'arrivo è aperto |
| Registro attività | Archivio locale | Contiene conteggi ed errori, non dati degli ospiti |

Su Android la fotocamera scrive per un momento una copia della foto nella cartella privata dell'app. L'app la elimina appena l'ha caricata, e ricontrolla a ogni avvio.

Se invece scatti la foto con la fotocamera del telefono e poi la scegli dalla galleria, **l'originale resta nella galleria**, e magari nel tuo cloud: cancellalo tu. Meglio usare **Scansiona documento**.

## Con chi comunica l'app

| Destinatario | Quando | Che cosa riceve |
|---|---|---|
| Portale Alloggiati Web | Accesso, verifica, invio, ricevute, elenco appartamenti | Credenziali e, per verifica e invio, i dati delle schedine |
| GitHub | Sul computer, una volta al giorno. Si può spegnere | La richiesta dell'ultima versione, nessun dato tuo o degli ospiti |
| Archivio dei modelli OCR (Amazon S3) | Quando premi **Scarica (12 MB)** | La sola richiesta dei file |
| ntfy | Solo se lo attivi | Frasi generiche, senza dati degli ospiti |
| Ollama | Solo se lo attivi | Le foto dei documenti, all'indirizzo che hai scelto |

Come ogni sito, questi servizi vedono anche l'indirizzo IP della tua connessione.

**Attenzione a Ollama**: se l'indirizzo è di un altro computer, le foto dei documenti escono dal dispositivo. L'app chiede conferma e rifiuta i modelli cloud.

## Cancellazione dei dati degli ospiti

In **Impostazioni > Ricevute** c'è l'opzione **Cancella i dati degli ospiti quando non servono più**, accesa in partenza. Funziona così:

- **arrivi inviati**: i dati si cancellano dopo lo scaricamento della ricevuta su quel dispositivo, o comunque quando sono passati i 30 giorni in cui era disponibile;
- **arrivi mai inviati**: si cancellano 7 giorni dopo la data di arrivo, più tardi se nel frattempo li hai modificati;
- **arrivi con esito incerto**: restano finché non indichi se le schedine ci sono.

Dell'arrivo restano la data, lo stato e il numero di ospiti. La cancellazione avviene mentre l'app è in funzione. Se spegni l'opzione, i dati restano finché non elimini l'account: valuta se ne hai davvero motivo.

Puoi eliminare una bozza in qualsiasi momento con **Elimina questo arrivo**.

## L'archivio locale non è cifrato

Chi può accedere al tuo utente del computer può leggere i dati degli ospiti ancora presenti. Per proteggerli:

1. usa una password, o un PIN, per computer e telefono;
2. attiva la cifratura del disco: BitLocker o Crittografia dispositivo su Windows, FileVault su macOS;
3. non condividere l'utente del computer con altre persone;
4. non mettere la cartella dei dati in uno spazio condiviso.

Il percorso della cartella è in **Impostazioni > Informazioni**, alla voce **Dati**.

## Backup

- **Android**: i dati dell'app sono esclusi dal backup su cloud e dal trasferimento verso un telefono nuovo.
- **iPhone**: la cartella dei dati è esclusa dai backup di iCloud e del computer.
- **Computer**: decide il tuo programma di backup. La copia può contenere i dati degli ospiti: proteggila.

Se cambi telefono devi quindi configurare di nuovo l'app. Prima scarica le ricevute su un computer: vedi [[Ricevute|Ricevute]].

## La WSKEY

Con utente, password e WSKEY si possono inviare schedine a tuo nome. Non inviarle a nessuno, nemmeno per chiedere assistenza. Se pensi che qualcuno le conosca, cambia la password sul portale e genera una nuova WSKEY.

## Togliere tutto da un dispositivo

1. Copia altrove le ricevute da conservare.
2. In **Impostazioni** elimina ogni account: così spariscono anche le credenziali dal portachiavi.
3. Disinstalla l'app.
4. Sul computer cancella la cartella dei dati, se è rimasta.

## Quando chiedi aiuto

Le segnalazioni su GitHub sono **pubbliche**. Non pubblicare schermate con dati di ospiti, documenti, ricevute o credenziali.
