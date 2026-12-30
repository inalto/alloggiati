# Lettura del documento

L'app legge i dati da una foto di carta d'identità, passaporto o altro documento e compila i campi. La lettura avviene **sul dispositivo**: la foto non viene salvata né inviata. L'unica eccezione è Ollama, una funzione avanzata spenta in partenza e descritta in fondo.

La lettura può sbagliare. **Confronta sempre i dati con il documento.**

## Che cosa cerca

- Le righe di lettere e simboli `<<<` stampate su passaporti e carte d'identità elettroniche. È la parte più affidabile, perché contiene cifre di controllo.
- Il codice fiscale, da cui ricava data e luogo di nascita e sesso.
- Il resto del testo stampato, meno sicuro.

## La prima volta: scaricare i modelli

Servono i modelli di riconoscimento del testo, circa 12 MB. Se non li hai scaricati al primo avvio, alla prima foto compare "Prima lettura: servono i modelli": premi **Scarica (12 MB)** e la foto viene letta subito dopo.

Poi la lettura funziona anche senza connessione.

## Leggere un documento

1. In un nuovo arrivo, al passo dell'ospite:
   - sul telefono premi **Scansiona documento** e scatta, oppure **Scegli dalla galleria**;
   - sul computer premi **Scegli la foto del documento**.
2. Inquadra il lato con le righe `<<<`, con il documento intero, buona luce e senza riflessi.
3. Aspetta la lettura. Se non vuoi aspettare premi **Annulla e compila a mano**.

<img src="https://raw.githubusercontent.com/inalto/alloggiati/master/apps/alloggiati/docs/screenshots/mobile-07-campi-letti.png" alt="Campi letti e da controllare" width="300">

4. I campi poco sicuri sono evidenziati e segnati **Da controllare**. In alto trovi quanti sono: tocca un nome per andare al campo.
5. Premi **Prossimo campo da controllare** finché li hai visti tutti. Correggi quelli sbagliati.
6. Premi **Ho controllato, continua**.

Finché restano campi da controllare **l'app non invia la schedina**.

## Aggiungere il retro o rifare la foto

- **Fotografa l'altro lato** (sul computer **Aggiungi l'altro lato**) completa i dati già letti. Se i due lati non coincidono, l'app lo segnala.
- **Rifai la foto** (sul computer **Cambia foto**) sostituisce i dati letti prima. Restano solo quelli scritti a mano.

Tocca la miniatura per ingrandire la foto e confrontarla con i campi. Le foto restano in memoria solo finché l'arrivo è aperto.

## Se il documento non viene letto

- Prova con più luce, il documento intero e senza riflessi.
- Tieni il telefono parallelo al documento.
- Sono accettate foto JPEG, PNG e WebP.
- Se non riesce, premi **Compila a mano**.

Alcuni dati non sono scritti nelle righe `<<<`, per esempio il comune di rilascio: a volte vanno inseriti a mano.

## Spegnere la lettura o liberare spazio

In **Impostazioni > Lettura dei documenti** puoi spegnere **Leggi i documenti dalle foto** o premere **Elimina i modelli**.

## Avanzato: aiuto da Ollama

Chi usa già [Ollama](https://ollama.com) può farsi proporre i campi che la lettura normale non trova. È più lento e i suoi dati sono sempre da controllare.

1. Apri **Impostazioni > Lettura dei documenti > Aiuto da un modello Ollama (avanzato)**.
2. Controlla **Indirizzo** e **Modello**, poi premi **Prova il collegamento**.
3. Accendi **Usa Ollama**.

Se l'indirizzo è quello di un altro computer, **le foto dei documenti vengono inviate a quel computer**: l'app ti chiede conferma. Fallo solo se il computer è tuo e la rete è fidata. I modelli cloud di Ollama sono rifiutati.
