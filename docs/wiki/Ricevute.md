# Ricevute

Per ogni giorno in cui hai inviato schedine il portale prepara una ricevuta in PDF. È la prova dell'invio e **va conservata per 5 anni**.

- La ricevuta è pronta **dal giorno dopo l'invio**.
- Il portale la offre per **30 giorni**, escluso oggi. Poi non è più scaricabile.
- La data è quella dell'**invio**, che può essere diversa da quella dell'arrivo.

![Elenco delle ricevute](https://raw.githubusercontent.com/inalto/alloggiati/master/apps/alloggiati/docs/screenshots/desktop-15-ricevute.png)

## Scaricamento automatico

**Sul computer** l'app scarica le ricevute ogni giorno, se è aperta o nell'area di notifica. Chiudere la finestra non la spegne: per uscire davvero usa **Esci** nel menu dell'icona. Su alcuni sistemi Linux l'icona non è disponibile e la chiusura termina l'app.

**Sul telefono** le ricevute si scaricano quando apri l'app, una volta al giorno. Ad app chiusa non succede nulla.

Per regolarlo:

1. Apri **Impostazioni**, sezione **Ricevute**.
2. Controlla che **Scarica da solo** sia acceso.
3. In **Non prima delle** scegli l'ora. In partenza sono le 09:00.
4. Sul computer accendi anche **Avvio > Apri all'accensione del computer**.

## Scaricare subito

1. Apri **Ricevute**.
2. Premi **Sincronizza ora**.

L'app chiede tutte le ricevute mancanti degli ultimi 30 giorni, comprese quelle di schedine inviate dal sito o da un altro dispositivo. La prima volta può volerci qualche minuto. Sul computer trovi la stessa voce nel menu dell'icona nell'area di notifica.

## Aprire e conservare i PDF

- Premi **Apri** accanto al giorno. Sul computer si apre il programma per i PDF, sul telefono il PDF compare nell'app.
- Sul computer, **Apri la cartella** mostra tutti i file, divisi per utente e anno.
- Per cambiare posto: **Impostazioni > Ricevute > Cambia cartella**. Vale per le ricevute nuove: quelle già scaricate restano dov'erano.

Per l'archivio di 5 anni usa il computer e **fai una copia di sicurezza della cartella**. Dal telefono i PDF si possono solo guardare: disinstallando l'app si perdono.

## Che cosa significano gli stati

| Stato | Significato |
|---|---|
| **Scaricata** | Il PDF è sul dispositivo |
| **Nessun invio** | Il portale non ha una ricevuta per quel giorno |
| **Non scaricata** | C'è stato un errore: l'app riprova alla prossima sincronizzazione |
| **File mancante** | Il PDF è stato spostato o cancellato |

Una ricevuta con "File mancante" viene riscaricata alla prossima sincronizzazione, se è ancora nei 30 giorni.

## "Scaricamento delle ricevute sospeso"

Il portale ha rifiutato le credenziali. L'app smette di provare finché non le correggi: premi **Aggiorna le credenziali** e segui [[Account e appartamenti|Account-e-appartamenti]].
