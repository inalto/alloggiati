# Alloggiati Web: tracciato record, web service e tabelle (report corretto, verificato il 29/12/2026)

## Esito della verifica
Posizioni, lunghezze, nomi dei metodi e SOAPAction del report originale sono **confermati** su WSDL, manuale WS, guida e DM. Correzioni e aggiunte rilevanti:
1. **Parametri `ref` nel WSDL**: `result`, `CSV` e `PDF` compaiono anche nelle *richieste* (opzionali). Vanno omessi, ma un generatore di codice li crea (§3).
2. **Nomi dei campi di esito**: il manuale WS nella tabella oggetti scrive `errorCod`/`errorDes`/`erroreDettaglio`. Quelli reali sono `ErroreCod`/`ErroreDes`/`ErroreDettaglio` (WSDL ed esempi).
3. **Famiglia**: l'esenzione dal documento nel DM copre l'altro coniuge e i figli **minorenni**, non qualsiasi familiare (§2).
4. **Testo dell'art. 109 c.3**: ora letto su Normattiva (§2).
5. **Ricevuta**: emessa il **giorno successivo** all'invio (FAQ Questura di Siracusa).
6. **Permanenza**: è il numero di notti dichiarate all'arrivo. Variazioni successive non si comunicano.
7. **Zero iniziale** nella permanenza: usato da due client indipendenti, non da uno solo.
8. **Omonimi**: esistono 5 nomi di comune attivi in due province. La chiave deve essere il codice, mai il nome.
9. **Licenze** dei repository controllate (§6).

## 0. Fonti primarie
- **[WS]** Manuale `WS_ALLOGGIATI` Rev. 01 del 24/01/2022, 21 pagine: https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Download/Manuali/MANUALEWS.pdf (Last-Modified 24/01/2022; è quello oggi linkato dalla pagina manuali)
- **[GUIDA]** Guida al servizio, cap. 12: https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Download/Manuali/MANUALEALBERGHI.pdf (Last-Modified 27/01/2022)
- **Pagina manuali**: https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/SupManuali.aspx
- **[DM]** DM 16/09/2021, GU n. 246 del 14/10/2021, pp. 12-16: https://www.gazzettaufficiale.it/eli/gu/2021/10/14/246/sg/pdf
- **[WSDL]** https://alloggiatiweb.poliziadistato.it/service/service.asmx?wsdl
- **Tabelle pubbliche**: https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Tabelle.aspx
- **FAQ portale**: https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/FAQ.aspx
- **FAQ Questure**: Siena https://questure.poliziadistato.it/statics/24/domande-frequenti-faq-2023.pdf?lang=it ; Siracusa https://questure.poliziadistato.it/statics/05/faq.pdf
- **Art. 109 TULPS**: https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1931-06-18;773~art109

Nessun metodo del web service è stato chiamato e nessuna credenziale è stata usata.

## 1. Tracciato record: 168 caratteri
[WS §4], [GUIDA §12] e [DM tabella 1] concordano. Le posizioni ufficiali sono 0-based inclusive.

| # | Campo | Pos. 0-based | Pos. 1-based | Slice Rust | Len | Formato | 16/17/18 | 19/20 |
|--|--|--|--|--|--|--|--|--|
|1|Tipo Alloggiato|0-1|1-2|0..2|2|codice 16-20|obbl.|obbl.|
|2|Data Arrivo|2-11|3-12|2..12|10|gg/mm/aaaa|obbl.|obbl.|
|3|Numero Giorni di Permanenza|12-13|13-14|12..14|2|numero, max 30|obbl.|obbl.|
|4|Cognome|14-63|15-64|14..64|50|spazi a destra|obbl.|obbl.|
|5|Nome|64-93|65-94|64..94|30|spazi a destra|obbl.|obbl.|
|6|Sesso|94|95|94..95|1|1=M, 2=F|obbl.|obbl.|
|7|Data Nascita|95-104|96-105|95..105|10|gg/mm/aaaa|obbl.|obbl.|
|8|Comune Nascita|105-113|106-114|105..114|9|codice Comuni|se nato in Italia, altrimenti 9 spazi|idem|
|9|Provincia Nascita|114-115|115-116|114..116|2|sigla, Roma=RM|se nato in Italia, altrimenti 2 spazi|idem|
|10|Stato Nascita|116-124|117-125|116..125|9|codice Stati, anche per Italia|obbl.|obbl.|
|11|Cittadinanza|125-133|126-134|125..134|9|codice Stati|obbl.|obbl.|
|12|Tipo Documento|134-138|135-139|134..139|5|codice Documenti|obbl.|5 spazi|
|13|Numero Documento|139-158|140-159|139..159|20|spazi a destra|obbl.|20 spazi|
|14|Luogo Rilascio Documento|159-167|160-168|159..168|9|codice Comune se rilasciato in Italia, altrimenti codice Stato|obbl.|9 spazi|

I campi 1-11 fanno 134 caratteri e valgono per tutti. I campi 12-14 fanno 34 caratteri: per 19 e 20 sono 34 spazi.

### Variante 174 (File Unico, Gestione Appartamenti) [WS tab. 2, DM tab. 2, GUIDA]
Sono i 168 caratteri più **ID Appartamento** in posizione 0-based 168-173 (1-based 169-174, `168..174`), 6 caratteri.
- È obbligatorio per 16/17/18. Per 19/20 le colonne dei PDF risultano disallineate nell'estrazione, quindi conviene **valorizzarlo su ogni riga**: la GUIDA dice che è l'ultima informazione "ad ogni riga".
- L'ID deve stare nell'elenco appartamenti e non essere disabilitato.
- **Padding non specificato.** VikBooking scrive l'ID come intero, a sinistra con spazi a destra. In `ListaAppartamenti` [WS] gli ID sono senza zeri (`0`, `1`, `3`...). L'esempio `000004` riguarda il parametro SOAP `int`, non il record.
- Si usa solo con `GestioneAppartamenti_FileUnico_Test/Send`.
- `GestioneAppartamenti_Test/Send` usano righe da 168 più il parametro SOAP `IdAppartamento`.

Raccomandazione: se possibile usare `GestioneAppartamenti_Send`, un appartamento per chiamata, che evita il dubbio sul padding.

### Terminatori ed encoding
- **File TXT**: CR+LF dopo ogni riga **tranne l'ultima**. Riga = 170 byte (176 per File Unico). Massimo **1000 righe** [GUIDA].
- **Web service**: ogni schedina è un elemento `<string>` di `ElencoSchedine`. Gli esempi non mostrano CRLF. Preservare gli spazi finali e fare l'escape XML (`&`, `<`).
- **Encoding, le fonti divergono**: DM all. 3.2.2 "ASCII standard", GUIDA "UTF-8", [WS] non dice nulla.
- **Scelta consigliata (deduzione)**: solo ASCII, che è valido in entrambe, con 1 carattere = 1 byte. Traslitterare i diacritici.
- Precedenti: VikBooking traslittera in ASCII; dropik converte `è`→`E'`, `à`→`A'` e simili.
- **Maiuscolo**: non imposto dalle fonti ufficiali, ma usato dalle tabelle ufficiali e da SergioArc69 e dropik. Consigliato.

### Formattazioni non specificate ufficialmente
- **Permanenza con zero iniziale** (`03`): lo fanno scifani (`{:02d}`) e dropik (`{Nights:D2}`).
- **Minimo 1**: solo in un commento di SergioArc69. Le FAQ di Siracusa parlano di "numero di notti", senza dire cosa mettere per un soggiorno senza pernottamento.
- **Nomi troppo lunghi**: VikBooking, SergioArc69 e dropik troncano a 50 e 30.

## 2. Tipi alloggiato e regole
Codici dal file ufficiale `?ID=3&N=TIPO_ALLOGGIATO`: **16** OSPITE SINGOLO, **17** CAPO FAMIGLIA, **18** CAPO GRUPPO, **19** FAMILIARE, **20** MEMBRO GRUPPO.

- **Ordine**: 19 e 20 nelle righe immediatamente successive al proprio capo [GUIDA, DM], con la **stessa data di arrivo** del capo [DM 3.2.2].
- L'accoppiamento 17→19 e 18→20 discende dai nomi dei codici.
- Nel portale l'invio per 17/18 si attiva solo dopo almeno un ospite aggiunto [GUIDA §3].
- **Data arrivo**: solo oggi o ieri [GUIDA]. Calcolarla in `Europe/Rome` (deduzione).
- **Permanenza**: massimo 30, dichiarata all'arrivo. Prolungamenti e partenze anticipate non si comunicano (FAQ Siena e Siracusa).
- **Nati all'estero o documenti esteri**: si indica lo Stato, non il comune.

### Documento [DM all. §2]
- **Nuclei familiari**: basta il documento di uno dei coniugi, che indica i dati dell'altro coniuge e dei figli **minorenni**.
- **Gruppi guidati**: basta quello del capogruppo.
- Le case di cura sono esentate.
- Ogni ospite deve comunque avere un documento valido; gli estremi si inseriscono solo per il capo (FAQ Siracusa).
- **Per l'app**: avvisare se un "familiare" adulto non è il coniuge. È un'interpretazione prudente: il servizio non ha un campo parentela.

### Termini
- **Art. 109 c.3 (Normattiva, versione in vigore dal 10/8/2019)**: entro 24 ore dall'arrivo.
- La nota (132) riporta l'inserimento, da parte del DL 53/2019 art. 5 c.1, di "**entro le sei ore** successive all'arrivo" per soggiorni **non superiori** a 24 ore, efficace dal 90° giorno dopo la pubblicazione del decreto attuativo.
- Il decreto è il DM 16/09/2021: in vigore dal **12/01/2022**, operativo dal 18/01/2022 (FAQ Siena). Le 6 ore sono anche nell'art. 1 del DM.
- L'obbligo vale anche per locazioni sotto i 30 giorni (DL 113/2018, art. 19-bis).

### Obblighi che incidono sul design
- **Art. 4-bis c.2 del DM 7/1/2013** (inserito dal DM 2021): cancellare i dati digitali trasmessi **non appena il sistema genera la ricevuta**; conservare la ricevuta per **5 anni**.
- Poiché la ricevuta arriva il giorno dopo, l'app può tenere i dati cifrati fino al download e poi cancellarli. Le foto dei documenti conviene eliminarle subito dopo l'estrazione.
- La ricevuta PDF contiene **solo** il numero di schedine del giorno e i dati di validazione [DM 4.1].
- Ricevute scaricabili per **30 giorni** (FAQ); via web service "ultimi 30gg escluso il giorno corrente" [WS]. La Questura non recupera quelle più vecchie (FAQ Siena).
- L'assenza della ricevuta indica che quel giorno non sono state inviate schedine (FAQ portale).
- Le schedine inviate si controllano solo in giornata ("Analisi Invii"). Il web service non ha un metodo equivalente.
- **Identificazione de visu**: secondo fonti secondarie, Consiglio di Stato n. 9101/2025 (21/11/2025) ha ripristinato l'obbligo, ammettendo il riconoscimento da remoto dal vivo. La foto del documento non sostituisce il riconoscimento. Fonte: https://www.teamsystem.com/magazine/horeca/self-check-in/ (sentenza non letta).

## 3. Web service SOAP
- **Endpoint** (WSDL): `https://alloggiatiweb.poliziadistato.it/service/Service.asmx`. Il manuale scrive `service.asmx`; il WSDL risponde anche in minuscolo.
- **Namespace**: `AlloggiatiService` (senza `http://`), `elementFormDefault="qualified"`.
- **Binding**: `ServiceSoap` (1.1) e `ServiceSoap12` (1.2), document/literal.
- **SOAPAction**: `AlloggiatiService/<Metodo>`, es. `AlloggiatiService/GestioneAppartamenti_FileUnico_Send`. Confermata per tutti i 12 metodi.
- **SOAP 1.2**: `Content-Type: application/soap+xml; charset=utf-8`. Il client scifani non manda alcuna action. Lo standard la prevede come parametro `action="..."` del Content-Type.
- **SOAP 1.1**: `Content-Type: text/xml; charset=utf-8` più header `SOAPAction: "AlloggiatiService/<Metodo>"`.
- **WSKEY**: si genera dal portale; una nuova al giorno al massimo; va rigenerata **a ogni cambio password** [GUIDA §10].

L'ordine degli elementi è quello del WSDL (`xs:sequence`):

| Metodo | Input | Output |
|--|--|--|
|GenerateToken|Utente, Password, WsKey|GenerateTokenResult (TokenInfo) + result (esito)|
|Authentication_Test|Utente, token|Authentication_TestResult|
|Test / Send|Utente, token, ElencoSchedine|TestResult o SendResult + result (ElencoSchedineEsito)|
|GestioneAppartamenti_Test / _Send|Utente, token, ElencoSchedine, IdAppartamento (int, obbligatorio)|`<Metodo>Result` + result|
|GestioneAppartamenti_FileUnico_Test / _Send|Utente, token, ElencoSchedine (righe da 174)|`<Metodo>Result` + result|
|Tabella|Utente, token, tipo (enum, obbligatorio)|TabellaResult + CSV (string)|
|Ricevuta|Utente, token, Data (dateTime, es. `2021-12-10T00:00:00`)|RicevutaResult + PDF (base64Binary)|
|GestioneAppartamenti_AggiungiAppartamento|Utente, token, Descrizione, ComuneCodice, Indirizzo, Proprietario (tutti string)|`<Metodo>Result`|
|GestioneAppartamenti_DisabilitaAppartamento|Utente, token, IdAppartamento (int)|`<Metodo>Result`|

**Attenzione alle maiuscole**: `Utente`, `Password`, `WsKey`, `Data`, `ElencoSchedine`, `IdAppartamento`, ma `token`, `tipo`, `result`, `esito`.

**Parametri `ref`**: nel WSDL le richieste hanno in coda anche `result` (GenerateToken, Test/Send e varianti), `CSV` (Tabella) e `PDF` (Ricevuta), con `minOccurs="0"`. Gli esempi ufficiali li omettono.

### Tipi
- `EsitoOperazioneServizio`: `esito` (boolean, obbligatorio), `ErroreCod`, `ErroreDes`, `ErroreDettaglio` (string opzionali, spesso vuoti: `<ErroreCod/>`). `ErroreCod` è string, non int.
- `TokenInfo`: `issued`, `expires` (dateTime), `token`.
- `ElencoSchedineEsito`: `SchedineValide` (int), `Dettaglio` (lista di `EsitoOperazioneServizio`).
- `ElencoSchedine`: `ArrayOfString`, elementi `<string>`.
- `issued`/`expires` nell'esempio: `2021-11-12T13:13:47.1540692+01:00`, cioè 7 decimali più offset. Usare un parser RFC 3339.

### Semantica
- `Dettaglio` riporta gli esiti "riga a riga".
- `esito` in `TestResult`/`SendResult` può essere `true` **anche con righe scartate**: nell'esempio [WS] di Test è `true` con 1 schedina valida su 3. Controllare sempre `Dettaglio` e `SchedineValide`.
- `Send` acquisisce **solo le schedine corrette**. Correggere e reinviare solo quelle scartate, come indica la GUIDA per i file.
- Il WSDL non ha metodi di annullamento, storico o verifica duplicati. Dopo un timeout di `Send` non ritentare in automatico: far controllare "Analisi Invii".
- Prima di `Send` chiamare sempre `Test`.
- Token: 1 ora nell'esempio. Usare `expires`.
- I metodi `GestioneAppartamenti_*` e la tabella `ListaAppartamenti` sono riservati alle utenze "Gestione Appartamenti".
- Il comune dell'appartamento deve stare nella provincia di competenza. Un appartamento disabilitato non si riabilita, va reinserito.

### Ricevute: comportamento osservato in client di terzi
- Verificare che i byte decodificati inizino con `%PDF-`: GAzie gestisce anche risposte testuali o con doppia codifica base64.
- VikBooking tratta come errore anche `esito=true` con `PDF` vuoto.
- Pianificazione consigliata: ogni giorno, recuperando tutti i giorni mancanti da ieri a 30 giorni fa.

## 4. Tabelle

### Via web service: `Tabella(tipo)`, CSV con separatore `;` [WS]
Enum: `Luoghi` (0), `Tipi_Documento` (1), `Tipi_Alloggiato` (2), `TipoErrore` (3), `ListaAppartamenti` (4). In SOAP si passa il **nome**.

| Tabella | Intestazione | Fonte |
|--|--|--|
|Luoghi|`Codice;Descrizione;Provincia;DataFineVal`|repo scifani|
|Tipi_Documento, Tipi_Alloggiato, TipoErrore|`Codice;Descrizione`|repo scifani|
|ListaAppartamenti|`IDAPP;Descrizione;COMUNE;PROV;Indirizzo;Proprietario`|esempio in [WS]; COMUNE è il nome|

Repo: https://github.com/scifani/myguesthouse/tree/main/registration/tables

### Download pubblico: separatore `,`
Base: `https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/ashx/Download.ashx`. Ricontrollato oggi: CRLF anche finale, solo ASCII, maiuscolo, nessuna virgoletta, numero di colonne costante.

| Query | Colonne | Righe dati |
|--|--|--|
|`?ID=0&N=COMUNI`|Codice,Descrizione,Provincia,DataFineVal|11294, di cui 3396 cessati|
|`?ID=1&N=STATI`|idem, Provincia=`ES`|236, di cui 4 cessati|
|`?ID=2&N=DOCUMENTI`|Codice,Descrizione|95|
|`?ID=3&N=TIPO_ALLOGGIATO`|Codice,Descrizione|5|

- `Codice`: 9 cifre per i luoghi. I comuni iniziano tutti per `4`, codici unici.
- `DataFineVal` vuota = attivo, altrimenti `dd/MM/yyyy HH:mm:ss`.
- Italia = `100000100`. Roma = `412058091` (RM). Apolide = `100000999`.
- **Stati cessati**: BOPHUTHATSWANA, CECOSLOVACCHIA (`100000210`), MACEDONIA (`100000253`, ora MACEDONIA DEL NORD `100000997`), S. VINCENT E GRENADINE (`100000533`, ora `100000797`).
- **Omonimi attivi**: CASTRO (LE, BG), LIVO (TN, CO), PEGLIO (CO, PU), SAMONE (TO, TN), SAN TEODORO (ME, NU). Mostrare sempre la provincia.
- 12 coppie nome+provincia compaiono sia attive sia cessate.
- Comuni cessati: la GUIDA li ammette come luogo di nascita. Scegliere in base alla data di nascita è una deduzione. Esempio: ABBADIA CERRETO MI `403015699` cessato il 05/03/1992, LO `403098001` attivo.
- Sigle storiche presenti: `PS`, `FO`, `FU`, `PL`, `ZA`.
- Descrizioni al massimo di 38 caratteri; almeno una è troncata (`CHALLANT SAINT ANSELME ET CHALLANT SAI`).
- Il parser deve accettare sia `,` sia `;`.

### Codici documento più comuni (file ufficiale)
| Codice | Descrizione |
|--|--|
|IDENT|CARTA DI IDENTITA'|
|IDELE|CARTA IDENTITA' ELETTRONICA|
|PASOR|PASSAPORTO ORDINARIO|
|PASDI|PASSAPORTO DIPLOMATICO|
|PASSE|PASSAPORTO DI SERVIZIO|
|PATEN|PATENTE DI GUIDA|
|PATNA|PATENTE NAUTICA|
|CIDIP|CARTA ID. DIPLOMATICA|
|CERID|CERTIFICATO D'IDENTITA'|
|RIFUG|TITOLO VIAGGIO RIF.POLIT.|
|PORM1..PORM5|licenze di porto d'armi|

Tutti i codici sono di 5 caratteri. Non esistono `PRESN`, `IDETC` né un codice "permesso di soggiorno".

## 5. Codici errore (TipoErrore)
Fonte di terzi: https://github.com/scifani/myguesthouse/blob/main/registration/tables/TipoErrore.csv. [WS] conferma solo 11 ("Dimensione Riga errata") e 12 ("Data di Arrivo Errata"), con le stesse descrizioni.

| Cod | Descrizione | Cod | Descrizione |
|--|--|--|--|
|1|UTENTE_INESISTENTE|11|SCHEDINA_FORMATO_NON_CORRETTO|
|2|UTENTE_NON_VALIDO|12|SCHEDINA_CAMPO_NON_CORRETTO|
|3|UTENTE_NON_ATTIVO|13|SCHEDINA_ERRORE_GENERALE|
|4|PASSWORD_NON_VALIDA|14|SCHEDINA_ERRORE_STORE|
|5|WSKEY_NON_VALIDA|40|APPARTAMENTO_CAMPO_NON_CORRETTO|
|6|WSKEY_ERRATA|41|APPARTAMENTO_ERRORE_STORE|
|7|WSKEY_NON_CORRISPONDENTE|50|ERRORE_RECUPERO_TABELLA|
|8|ERRORE_CREAZIONE_TOKEN|51|ERRORE_RECUPERO_RICEVUTA|
|9|ERRORE_AUTENTICAZIONE|60|SERVIZIO_IN_MANUTENZIONE|
|10|ERRORE_PARAMETRO_ERRATO|99|ERRORE_GENERALE|

## 6. Implementazioni open source
| Repo | Linguaggio | Licenza | Note |
|--|--|--|--|
|https://github.com/SergioArc69/invio_schedine-alloggiatiweb|C#/WPF|GPL-3.0|WSDL, Test/Send, ricevute|
|https://github.com/devincentiis/GAzie|PHP|GPL-2.0|`modules/vacation_rental/API_Polizia.php`|
|https://github.com/WordPressBugBounty/plugins-vikbooking|PHP|GPL-2+ (header del file)|`vikbooking/admin/helpers/report/alloggiati_polizia.php`|
|https://github.com/scifani/myguesthouse|Python|nessuna rilevata da GitHub|SOAP 1.2, MRZ|
|https://github.com/dropik/booking-calendar-api|C#|nessuna rilevata da GitHub|composizione record in `TrackedRecordsComposer.cs`|
|https://github.com/lob3l/DatiAlloggiatiWeb|JSON|nessuna rilevata da GitHub|tabelle, ultimo push 11/07/2025|

Senza licenza il codice non è riusabile: usarlo solo come riferimento. Il codice GPL imporrebbe la GPL all'app.

**Errori di scifani da non copiare**:
- data di nascita riempita con `0`;
- sesso `X` se ignoto (ammessi solo 1 e 2);
- stato di nascita dedotto dal paese emittente nella MRZ: la MRZ riporta emittente e cittadinanza, **non** il luogo di nascita;
- secondo il suo commento, `birth_city` = codice stato per i nati all'estero, mentre la GUIDA chiede 9 spazi.

Una ricerca mirata non ha trovato crate Rust per Alloggiati Web. Esistono generatori SOAP generici (es. https://docs.rs/crate/soafe/latest), non valutati.

## Raccomandazione
Il tracciato è affidabile e si può implementare così com'è: 168 caratteri, posizioni e SOAPAction confermate su WSDL, manuale, guida e DM.

- **Client SOAP**: scriverlo a mano in Rust (reqwest + quick-xml, SOAP 1.2). I metodi sono solo 12 e un generatore creerebbe anche i parametri `ref` superflui (`result`, `CSV`, `PDF`).
- **Record**: solo ASCII maiuscolo traslitterato, permanenza a due cifre con zero, spazi a destra, controllo che la riga sia lunga esattamente 168 byte.
- **Appartamenti**: preferire `GestioneAppartamenti_Send` con `IdAppartamento` intero al File Unico da 174, il cui padding non è documentato.
- **Invio**: chiamare sempre `Test` prima di `Send`, leggere `Dettaglio` riga per riga e non ritentare in automatico dopo un timeout di `Send`.
- **Ricevute**: job giornaliero che recupera tutti i giorni mancanti da ieri a 30 giorni fa, verifica `%PDF-`, archivia per 5 anni e poi cancella i dati degli ospiti.
- **Tabelle**: includere nell'app i CSV pubblici e aggiornarli senza login. Usare il codice come chiave e mostrare sempre la provincia.
- **Precompilazione da foto**: il luogo di nascita non è nella MRZ, quindi va letto con OCR dal documento o chiesto all'utente.

Prima del rilascio serve una prova con `Test` (che non invia nulla) fatta dall'utente con le proprie credenziali, per chiarire accenti, minuscole e padding.

## Incertezze
- Encoding: il DM dice 'ASCII standard', la guida 'UTF-8', il manuale WS tace. Non verificato se il server accetti accenti o minuscole.
- Padding di ID Appartamento nel record da 174: non specificato. L'unico precedente trovato è VikBooking (spazi a destra). L'obbligatorietà per 19/20 è dedotta, perché le colonne dei PDF sono disallineate nell'estrazione testo.
- Zero iniziale e minimo 1 nella permanenza: non specificati dalle fonti ufficiali. Non è chiaro cosa indicare per un soggiorno senza pernottamento.
- TipoErrore e le intestazioni CSV di Luoghi, Tipi_Documento, Tipi_Alloggiato e TipoErrore via web service vengono da un repository di terzi. Il manuale conferma solo il separatore ';', i codici 11 e 12 e l'intestazione di ListaAppartamenti.
- Quoting di eventuali ';' nei campi liberi di ListaAppartamenti: ignoto.
- Limite di 1000 righe documentato solo per il file TXT. Per Send via web service non è documentato alcun limite.
- Comportamento di Send con capo scartato e componenti validi, con duplicati, o con un 17/18 senza componenti: non documentato.
- Che Dettaglio segua lo stesso ordine delle righe inviate è implicito nella formula 'riga a riga' e negli esempi, non dichiarato in modo esplicito.
- Risposta di Ricevuta per un giorno senza invii (codice errore, PDF vuoto o testo) non documentata. La ricevuta è emessa il giorno dopo secondo la FAQ di Siracusa, ma l'orario non è noto.
- Durata del token: 1 ora solo nell'esempio del manuale. Rate limit e scadenza periodica della password non trovati.
- Il server non è stato provato: resta non verificato se SOAP 1.2 richieda il parametro action. scifani non lo invia, ma non ho prove dirette che il suo client funzioni in produzione.
- Sentenza del Consiglio di Stato n. 9101/2025 nota solo da fonti secondarie; il testo non è stato letto.
- Il DM non dice se i familiari adulti diversi dal coniuge vadano registrati come 16: l'avviso proposto è un'interpretazione prudente. La FAQ di Siracusa parla genericamente di capo famiglia.
- Data di entrata in vigore 12/01/2022 e operatività 18/01/2022: dalla FAQ della Questura di Siena, coerenti con i 90 giorni del DM.
- Le tabelle dei PDF sono state lette tramite estrazione testo, senza rendering delle pagine. DA/A e lunghezze si leggono però riga per riga nella tabella 1 del manuale WS e concordano con il testo della guida.
- Le licenze 'nessuna rilevata' derivano dai metadati GitHub: non ho cercato indicazioni di licenza nei README.
- L'assenza di crate Rust si basa su una sola ricerca web, non su una ricerca diretta in crates.io.
