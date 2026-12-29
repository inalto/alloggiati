# Web service SOAP di Alloggiati Web: report corretto (verificato il 29/12/2026)

## Correzioni rispetto alla versione precedente
1. **Codici 100-104: da eliminare.** Non compaiono nella tabella ufficiale `TipoErrore`, che ha solo 20 codici (§9). Credenziali e WSKEY errate usano i codici 1-7. Il "100" della PR doorstep #90 è probabilmente un valore di fixture.
2. **La tabella `TipoErrore` completa è reperibile.** Due repository indipendenti la pubblicano con contenuto identico.
3. **Gli errori reali sono in parte noti.** Un terzo ha catturato 4 risposte del servizio, un altro ne descrive altre (§4).
4. **`<IdAppartamento>000004</IdAppartamento>`** nel manuale è negli esempi di `GestioneAppartamenti_Test/_Send` (parametro `int`), non nel FileUnico. Non prova nulla sul riempimento del campo 168-173.
5. **CSV di `Tabella` via WS**: separatore `;` anche per `Luoghi`, `Tipi_Documento`, `Tipi_Alloggiato` e `TipoErrore`. `Luoghi` contiene comuni **e** stati insieme.
6. **Gli esempi del manuale sono in SOAP 1.2**, non 1.1. Funzionano entrambi i binding.
7. **Nomi nel manuale**: la tabella di §3.2 scrive `errorCod`, `errorDes`, `erroreDettaglio`. I nomi giusti (WSDL ed esempi XML) sono `ErroreCod`, `ErroreDes`, `ErroreDettaglio`.

Nomi dei campi, tipi, ordine, SOAPAction, offset e lunghezze del report precedente risultano corretti.

## 0. Fonti
**Primarie**
- WSDL: https://alloggiatiweb.poliziadistato.it/service/service.asmx?WSDL (28.736 byte, SHA-256 `36d5279a0577f0b116ac74f6664246532685bc0178b1d6c6a1f7926c11235cab`). È lo stesso hash usato da provider-lab nella prova dal vivo del 23/12/2026.
- Help: `https://alloggiatiweb.poliziadistato.it/service/service.asmx?op=<Nome>`
- Manuale WS Rev. 01 del 24/01/2022: https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Download/Manuali/MANUALEWS.pdf
- Manuale utente: https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Download/Manuali/MANUALEALBERGHI.pdf
- FAQ: https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/FAQ.aspx
- Home (avvisi e termini): https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/
- Contenuto della ricevuta: https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Download/Info/RICDIGALLO.pdf

**Codice di terzi (non ufficiale)**
- [A] https://github.com/stay-tips/provider-lab/pull/6 : confronto dal vivo del 23/12/2026 di GenerateToken, Authentication_Test, Test e Tabella.
- [B] https://github.com/darkrei08/cron-alloggiati-web : 4 risposte di errore catturate dal servizio in `contracts/fixtures/soap`; run autenticato di Ricevuta del 03/12/2026.
- [C] https://github.com/scifani/myguesthouse : client Python e tabelle in formato WS (`registration/tables`).
- [D] https://github.com/GiovanniBishara/Mochi-Pocket : client ricevute in PowerShell.
- [E] VikBooking, copia in https://github.com/WordPressBugBounty/plugins-vikbooking (`vikbooking/admin/helpers/report/alloggiati_polizia.php`): usa FileUnico.
- [F] https://github.com/devincentiis/GAzie (`modules/vacation_rental/API_Polizia.php`).

Ho fatto solo GET su risorse pubbliche. Non ho chiamato nessun metodo SOAP.

## 1. Protocollo
- Endpoint: `https://alloggiatiweb.poliziadistato.it/service/service.asmx`. Nel WSDL il path è `/service/Service.asmx`. Server IIS/10.0, ASP.NET 4.0.
- Solo HTTPS sulla porta standard: in HTTP semplice la connessione si chiude senza risposta, sulla 8080 va in timeout. La FAQ rimanda all'URL HTTPS.
- Namespace: `AlloggiatiService` (stringa, non URL), `elementFormDefault="qualified"`.
- Binding SOAP 1.1 e 1.2, document/literal.
- SOAPAction: `"AlloggiatiService/<Operazione>"`, verificata per tutte e 12.
- SOAP 1.1: `Content-Type: text/xml; charset=utf-8` più header `SOAPAction`. Envelope `http://schemas.xmlsoap.org/soap/envelope/`.
- SOAP 1.2: `Content-Type: application/soap+xml; charset=utf-8`. Envelope `http://www.w3.org/2003/05/soap-envelope`.
- Operazioni (12): GenerateToken, Authentication_Test, Test, Send, GestioneAppartamenti_Test, GestioneAppartamenti_Send, GestioneAppartamenti_FileUnico_Test, GestioneAppartamenti_FileUnico_Send, GestioneAppartamenti_AggiungiAppartamento, GestioneAppartamenti_DisabilitaAppartamento, Tabella, Ricevuta.

## 2. Tipi (WSDL, in ordine di serializzazione)
```
EsitoOperazione            { esito: boolean 1..1; ErroreCod: string 0..1; ErroreDes: string 0..1 }
EsitoOperazioneServizio    extends EsitoOperazione { ErroreDettaglio: string 0..1 }
TokenInfo                  { issued: dateTime 1..1; expires: dateTime 1..1; token: string 0..1 }
ElencoSchedineEsito        { SchedineValide: int 1..1; Dettaglio: ArrayOfEsitoOperazioneServizio 0..1 }
ArrayOfEsitoOperazioneServizio { EsitoOperazioneServizio 0..n nillable }
ArrayOfString              { string 0..n nillable }
TipoTabella (enum string)  Luoghi | Tipi_Documento | Tipi_Alloggiato | TipoErrore | ListaAppartamenti
```
Il manuale numera l'enum da 0 a 4 nello stesso ordine. Nell'XML va il nome.

## 3. Parametri e risposte

| Operazione | Input (ordine e tipo) | Figli di `<Op>Response` |
|---|---|---|
| GenerateToken | Utente, Password, WsKey: string, [result] | GenerateTokenResult:TokenInfo, **result**:EsitoOperazioneServizio |
| Authentication_Test | Utente, token: string | Authentication_TestResult:Esito |
| Test / Send | Utente, token, ElencoSchedine:ArrayOfString, [result] | TestResult / SendResult:Esito, result:ElencoSchedineEsito |
| GestioneAppartamenti_Test / _Send | Utente, token, ElencoSchedine, IdAppartamento:**int 1..1**, [result] | `<Op>Result`:Esito, result:ElencoSchedineEsito |
| GestioneAppartamenti_FileUnico_Test / _Send | Utente, token, ElencoSchedine (righe da 174), [result] | `<Op>Result`:Esito, result:ElencoSchedineEsito |
| GestioneAppartamenti_AggiungiAppartamento | Utente, token, Descrizione, ComuneCodice, Indirizzo, Proprietario: string | `<Op>Result`:Esito |
| GestioneAppartamenti_DisabilitaAppartamento | Utente, token, IdAppartamento:**int 1..1** | `<Op>Result`:Esito |
| Tabella | Utente, token, tipo:**TipoTabella 1..1**, [CSV:string] | TabellaResult:Esito, CSV:string |
| Ricevuta | Utente, token, Data:**dateTime 1..1**, [PDF:base64Binary] | RicevutaResult:Esito, PDF:base64Binary |

- `Esito` = EsitoOperazioneServizio. Le string hanno `minOccurs=0` nel WSDL, ma sono obbligatorie nella pratica.
- I campi tra [ ] sono output che ASP.NET elenca anche nella richiesta. Si possono omettere: gli esempi del manuale e i client [C], [E], [F] li omettono.
- Il manuale indica `Descrizione` come "Lista di string". È un refuso: nel WSDL è `string`.

**Trappole per il parser**
- In GenerateToken l'esito sta nel nodo fratello `<result>`, non in `GenerateTokenResult`.
- Nodo `result` e nodo `<Op>Result` sono due livelli diversi. Vanno controllati l'esito generale e poi ogni elemento di `result/Dettaglio`, "riga a riga".
- **Gli elementi opzionali possono mancare davvero.** Con GenerateToken rifiutato manca `GenerateTokenResult`. Con token errato `Test` non restituisce `result` [A] e `Ricevuta` non restituisce `PDF` [B]. In Rust servono `Option<T>`.
- Gli errori applicativi osservati arrivano con HTTP 200 ed `esito=false`, non come SOAP Fault [B]. I Fault vanno gestiti comunque.
- Il base64 di `PDF` può contenere a capo: rimuovere gli spazi prima di decodificare e controllare che inizi con `%PDF-`. [F] prevede anche un ramo per contenuto testuale non PDF.
- `Send` acquisisce solo le righe corrette: l'accettazione può essere parziale.
- Le pagine di help mostrano solo `ErroreDettaglio`; WSDL e manuale confermano tutti e quattro i campi.

## 4. Envelope
Involucro SOAP 1.1 per tutte le operazioni:
```
POST /service/Service.asmx HTTP/1.1
Host: alloggiatiweb.poliziadistato.it
Content-Type: text/xml; charset=utf-8
SOAPAction: "AlloggiatiService/<Operazione>"

<?xml version="1.0" encoding="utf-8"?>
<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
  <soap:Body>...</soap:Body>
</soap:Envelope>
```
`OK` abbrevia `<esito>true</esito><ErroreCod/><ErroreDes/><ErroreDettaglio/>`. Le risposte positive seguono gli esempi del manuale.

### GenerateToken
```xml
<GenerateToken xmlns="AlloggiatiService"><Utente>XX000000</Utente><Password>***</Password><WsKey>***</WsKey></GenerateToken>

<GenerateTokenResponse xmlns="AlloggiatiService">
  <GenerateTokenResult>
    <issued>2021-11-12T13:13:47.1540692+01:00</issued>
    <expires>2021-11-12T14:13:47.1540692+01:00</expires>
    <token>...</token>
  </GenerateTokenResult>
  <result>OK</result>
</GenerateTokenResponse>
```
Le date hanno 7 decimali e offset: usare un parser RFC 3339.

Errore reale catturato con utente inesistente [B]:
```xml
<GenerateTokenResponse xmlns="AlloggiatiService">
  <result><esito>false</esito><ErroreCod>1</ErroreCod><ErroreDes>UTENTE_INESISTENTE</ErroreDes><ErroreDettaglio/></result>
</GenerateTokenResponse>
```

### Authentication_Test
```xml
<Authentication_Test xmlns="AlloggiatiService"><Utente>XX000000</Utente><token>T</token></Authentication_Test>

<Authentication_TestResponse xmlns="AlloggiatiService"><Authentication_TestResult>OK</Authentication_TestResult></Authentication_TestResponse>
```
Errore reale con token non valido (stesso schema in `TabellaResult`, con `<CSV/>`, e in `RicevutaResult`) [B]:
```xml
<esito>false</esito><ErroreCod>9</ErroreCod><ErroreDes>ERRORE_AUTENTICAZIONE</ErroreDes><ErroreDettaglio>Token non valido:Utente non valido</ErroreDettaglio>
```
[A] riporta anche il dettaglio `Token non valido:Decrypt Token non riuscito`. Confrontare il codice, non il testo.

### Test
```xml
<Test xmlns="AlloggiatiService">
  <Utente>XX000000</Utente><token>T</token>
  <ElencoSchedine><string>riga168_a</string><string>riga168_b</string><string>riga168_c</string></ElencoSchedine>
</Test>

<TestResponse xmlns="AlloggiatiService">
  <TestResult>OK</TestResult>
  <result>
    <SchedineValide>1</SchedineValide>
    <Dettaglio>
      <EsitoOperazioneServizio><esito>false</esito><ErroreCod>11</ErroreCod><ErroreDes>SCHEDINA_FORMATO_NON_CORRETTO</ErroreDes><ErroreDettaglio>Dimensione Riga errata</ErroreDettaglio></EsitoOperazioneServizio>
      <EsitoOperazioneServizio>OK</EsitoOperazioneServizio>
      <EsitoOperazioneServizio><esito>false</esito><ErroreCod>12</ErroreCod><ErroreDes>SCHEDINA_CAMPO_NON_CORRETTO</ErroreDes><ErroreDettaglio>Data di Arrivo Errata</ErroreDettaglio></EsitoOperazioneServizio>
    </Dettaglio>
  </result>
</TestResponse>
```
`TestResult/esito` è `true` anche se alcune righe sono errate.

### Send
```xml
<Send xmlns="AlloggiatiService"><Utente>XX000000</Utente><token>T</token><ElencoSchedine><string>riga168</string></ElencoSchedine></Send>

<SendResponse xmlns="AlloggiatiService"><SendResult>OK</SendResult>
  <result><SchedineValide>1</SchedineValide><Dettaglio><EsitoOperazioneServizio>OK</EsitoOperazioneServizio></Dettaglio></result>
</SendResponse>
```

### GestioneAppartamenti_Test e GestioneAppartamenti_Send
Sostituire `_Test` con `_Send` in tutti i nomi.
```xml
<GestioneAppartamenti_Test xmlns="AlloggiatiService"><Utente>XX000000</Utente><token>T</token><ElencoSchedine><string>riga168</string></ElencoSchedine><IdAppartamento>4</IdAppartamento></GestioneAppartamenti_Test>

<GestioneAppartamenti_TestResponse xmlns="AlloggiatiService"><GestioneAppartamenti_TestResult>OK</GestioneAppartamenti_TestResult>
  <result><SchedineValide>1</SchedineValide><Dettaglio><EsitoOperazioneServizio>OK</EsitoOperazioneServizio></Dettaglio></result>
</GestioneAppartamenti_TestResponse>
```
Il manuale scrive `000004`, che come `xs:int` equivale a `4`.

### GestioneAppartamenti_FileUnico_Test e GestioneAppartamenti_FileUnico_Send
Sostituire `_Test` con `_Send` in tutti i nomi.
```xml
<GestioneAppartamenti_FileUnico_Test xmlns="AlloggiatiService"><Utente>XX000000</Utente><token>T</token><ElencoSchedine><string>riga174</string></ElencoSchedine></GestioneAppartamenti_FileUnico_Test>

<GestioneAppartamenti_FileUnico_TestResponse xmlns="AlloggiatiService"><GestioneAppartamenti_FileUnico_TestResult>OK</GestioneAppartamenti_FileUnico_TestResult>
  <result><SchedineValide>1</SchedineValide><Dettaglio><EsitoOperazioneServizio>OK</EsitoOperazioneServizio></Dettaglio></result>
</GestioneAppartamenti_FileUnico_TestResponse>
```

### GestioneAppartamenti_AggiungiAppartamento
```xml
<GestioneAppartamenti_AggiungiAppartamento xmlns="AlloggiatiService"><Utente>XX000000</Utente><token>T</token><Descrizione>Casa A</Descrizione><ComuneCodice>415063049</ComuneCodice><Indirizzo>Via X 8</Indirizzo><Proprietario>Nome</Proprietario></GestioneAppartamenti_AggiungiAppartamento>

<GestioneAppartamenti_AggiungiAppartamentoResponse xmlns="AlloggiatiService"><GestioneAppartamenti_AggiungiAppartamentoResult>OK</GestioneAppartamenti_AggiungiAppartamentoResult></GestioneAppartamenti_AggiungiAppartamentoResponse>
```
`415063049` è NAPOLI. Il comune deve essere nella provincia di competenza dell'utente. Il nuovo ID non viene restituito: rileggerlo con `Tabella(ListaAppartamenti)`.

### GestioneAppartamenti_DisabilitaAppartamento
```xml
<GestioneAppartamenti_DisabilitaAppartamento xmlns="AlloggiatiService"><Utente>XX000000</Utente><token>T</token><IdAppartamento>7</IdAppartamento></GestioneAppartamenti_DisabilitaAppartamento>

<GestioneAppartamenti_DisabilitaAppartamentoResponse xmlns="AlloggiatiService"><GestioneAppartamenti_DisabilitaAppartamentoResult>OK</GestioneAppartamenti_DisabilitaAppartamentoResult></GestioneAppartamenti_DisabilitaAppartamentoResponse>
```
Irreversibile: l'appartamento va reinserito (manuale utente §8).

### Tabella
```xml
<Tabella xmlns="AlloggiatiService"><Utente>XX000000</Utente><token>T</token><tipo>ListaAppartamenti</tipo></Tabella>

<TabellaResponse xmlns="AlloggiatiService"><TabellaResult>OK</TabellaResult>
  <CSV>IDAPP;Descrizione;COMUNE;PROV;Indirizzo;Proprietario
0;VILLA XX INT. 10;LIGNANO-SABBIADORO;UD;VIA CEN N. 5;COGNOME PAOLO</CSV>
</TabellaResponse>
```
Nell'esempio ufficiale gli ID partono da **0** e non sono contigui (0, 1, 3, 4, 5, 9). Non trattare 0 come "assente".

### Ricevuta
```xml
<Ricevuta xmlns="AlloggiatiService"><Utente>XX000000</Utente><token>T</token><Data>2026-12-28T00:00:00</Data></Ricevuta>

<RicevutaResponse xmlns="AlloggiatiService"><RicevutaResult>OK</RicevutaResult><PDF>JVBERi0x...</PDF></RicevutaResponse>
```
`Data` va inviata a mezzanotte e senza fuso, come nel manuale.

## 5. Limiti e regole
- **Token**: validità temporanea, legata all'utente. Il manuale non dichiara la durata; nell'esempio `expires - issued = 1 h`. Usare `expires` con un margine.
- **WSKEY**: menu utente, "Chiave Web Service". Un solo nuovo codice al giorno; va rigenerata a ogni cambio password (manuale utente §10).
- **Righe per invio**: massimo **1000**, file UTF-8, per il file caricato dal portale (manuale utente §12). Per il WS non c'è un limite dichiarato. Restare a 1000 o meno senza separare un capo dai suoi componenti.
- **Ricevute**: "Ultimi 30gg escluso il giorno corrente" (manuale WS). Una per data di invio; assenza = nessun invio in quella data (FAQ). Conservazione 5 anni in digitale (FAQ). Nessun metodo elenca le date disponibili.
- **Contenuto della ricevuta**: ID univoco `XXXX00000001-YY` (anno, sigla provincia), data, struttura, Questura e **numero totale** di schedine (RICDIGALLO.pdf). L'elenco documentato non comprende i nominativi: l'app deve tenere il proprio registro degli invii.
- **Data di arrivo**: solo oggi o ieri. [A] conferma dal vivo: altrimenti codice 12, "Data di Arrivo Errata". Calcolare con il fuso `Europe/Rome`.
- **Termini**: entro 24 ore dall'arrivo. Per soggiorni brevi il manuale utente dice entro 6 ore (non oltre 24 ore), la home dice "all'arrivo stesso" (inferiori a 24 ore). Invio immediato consigliato.
- **Permanenza**: al massimo 30 giorni.
- **Verifica invii**: "Analisi" mostra solo la giornata odierna e non ha un equivalente nel WSDL.
- **Manutenzioni**: avvisi per il 09/12/2026 (09-12) e il 13/10/2026 (09-11). Esiste il codice 60 `SERVIZIO_IN_MANUTENZIONE`.

## 6. Struttura singola e gestione appartamenti
- **Struttura singola**: `Test`/`Send`, righe da 168.
- **Gestione Appartamenti** (categoria di utenza): il manuale riserva a questa categoria i metodi `GestioneAppartamenti_*` e `Tabella(ListaAppartamenti)`.
  - Un appartamento per chiamata: `GestioneAppartamenti_Test/_Send`, righe da 168 più `IdAppartamento:int`.
  - Più appartamenti: `FileUnico_*`, righe da 174 con ID in 168-173.
  - L'ID deve essere di un appartamento attivo (colonna `IDAPP`).
- Il WSDL non offre un metodo per conoscere la categoria: chiederla in configurazione.

## 7. Tracciato record (manuale WS §4, offset da 0, estremi inclusi)
| Offset | Lung. | Campo | 16/17/18 | 19/20 |
|---|---|---|---|---|
| 0-1 | 2 | Tipo alloggiato | obbl. | obbl. |
| 2-11 | 10 | Data arrivo `gg/mm/aaaa` | obbl. | obbl. |
| 12-13 | 2 | Giorni di permanenza (max 30) | obbl. | obbl. |
| 14-63 | 50 | Cognome | obbl. | obbl. |
| 64-93 | 30 | Nome | obbl. | obbl. |
| 94 | 1 | Sesso 1=M, 2=F | obbl. | obbl. |
| 95-104 | 10 | Data di nascita `gg/mm/aaaa` | obbl. | obbl. |
| 105-113 | 9 | Comune di nascita | se nato in Italia, altrimenti 9 spazi | idem |
| 114-115 | 2 | Provincia di nascita (Roma = RM) | se nato in Italia, altrimenti 2 spazi | idem |
| 116-124 | 9 | Stato di nascita | obbl. | obbl. |
| 125-133 | 9 | Cittadinanza | obbl. | obbl. |
| 134-138 | 5 | Tipo documento | obbl. | spazi |
| 139-158 | 20 | Numero documento | obbl. | spazi |
| 159-167 | 9 | Luogo di rilascio (comune o stato) | obbl. | spazi |
| 168-173 | 6 | ID appartamento (solo FileUnico) | obbl. | obbl. |

- Totali: 134 + 34 = 168; con ID 174. Il CR+LF (170/176) serve solo nel file, tranne che sull'ultima riga.
- Nel WS ogni riga è un `<string>`. Il client [E] invia 168/174 caratteri senza CR+LF.
- Riempimento a destra con spazi. Contare caratteri, non byte UTF-8, e fare l'escape XML senza trim.
- Campo ID a 6 caratteri: [E] scrive l'intero allineato a sinistra con spazi a destra (`4     `). È prassi di un client diffuso, non una regola ufficiale.
- Familiari e membri (19/20) vanno subito dopo il loro capo.
- Tipi: 16 OSPITE SINGOLO, 17 CAPO FAMIGLIA, 18 CAPO GRUPPO, 19 FAMILIARE, 20 MEMBRO GRUPPO.

## 8. Tabelle
**Download pubblico senza login**: `https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/ashx/Download.ashx?ID=0&N=COMUNI`, poi `ID=1&N=STATI`, `ID=2&N=DOCUMENTI`, `ID=3&N=TIPO_ALLOGGIATO`.
- Separatore **virgola**, CRLF, senza BOM.
- Intestazioni: `Codice,Descrizione,Provincia,DataFineVal` (comuni e stati), `Codice,Descrizione` (le altre).
- Righe dati oggi: 11.294 comuni (3.396 cessati, con `DataFineVal` tipo `31/12/1983 00:00:00`), 236 stati, 95 documenti, 5 tipi.
- Tutti i codici comune hanno 9 cifre. 861 nomi hanno più di un codice: disambiguare con provincia e validità.
- Negli stati `Provincia` vale `ES`, anche per ITALIA = `100000100`. Non copiarla nel campo provincia del record.
- Documenti utili: `IDENT` carta di identità, `IDELE` carta di identità elettronica, `PASOR` passaporto ordinario, `PATEN` patente di guida.

**Via WS**: separatore `;` con riga di intestazione. `Luoghi` unisce comuni e stati ([A], [C]). `TipoErrore` e `ListaAppartamenti` si ottengono solo via WS.

## 9. Codici errore (`TipoErrore`)
Tabella scaricata dal servizio il 23/12/2026 secondo [A] (`docs/alloggiati-web/tipo_errore.csv`) e identica in [C] (`registration/tables/TipoErrore.csv`). Il manuale conferma direttamente solo 11 e 12.

| Cod | Descrizione | Cod | Descrizione |
|---|---|---|---|
| 1 | UTENTE_INESISTENTE | 11 | SCHEDINA_FORMATO_NON_CORRETTO |
| 2 | UTENTE_NON_VALIDO | 12 | SCHEDINA_CAMPO_NON_CORRETTO |
| 3 | UTENTE_NON_ATTIVO | 13 | SCHEDINA_ERRORE_GENERALE |
| 4 | PASSWORD_NON_VALIDA | 14 | SCHEDINA_ERRORE_STORE |
| 5 | WSKEY_NON_VALIDA | 40 | APPARTAMENTO_CAMPO_NON_CORRETTO |
| 6 | WSKEY_ERRATA | 41 | APPARTAMENTO_ERRORE_STORE |
| 7 | WSKEY_NON_CORRISPONDENTE | 50 | ERRORE_RECUPERO_TABELLA |
| 8 | ERRORE_CREAZIONE_TOKEN | 51 | ERRORE_RECUPERO_RICEVUTA |
| 9 | ERRORE_AUTENTICAZIONE | 60 | SERVIZIO_IN_MANUTENZIONE |
| 10 | ERRORE_PARAMETRO_ERRATO | 99 | ERRORE_GENERALE |

Trattamento suggerito (scelta di progetto):
- 1-7: errore di configurazione, nessun retry automatico.
- 9: rigenerare il token una sola volta.
- 11-12: correggere la schedina.
- 60: riprovare più tardi.
- 8, 13, 14, 50, 99: retry limitato, ma **mai automatico su `Send`** se l'esito è incerto.
- 51: per le ricevute è generico. Secondo un commento in [D] è il codice osservato sul servizio; il giorno senza invii si distingue solo da `ErroreDettaglio`.

## Raccomandazione
Costruire il client Rust con envelope SOAP 1.1 scritti a mano, reqwest con rustls e quick-xml, senza generatore da WSDL: le operazioni sono 12 e lo schema è piccolo.

1. Modellare come Option<T> tutti gli elementi con minOccurs=0. GenerateTokenResult, result e PDF mancano davvero nelle risposte di errore osservate.
2. Usare la tabella TipoErrore a 20 codici (1-14, 40, 41, 50, 51, 60, 99) ed eliminare i codici 100-104. Prevedere un ramo "codice sconosciuto" che mostri ErroreDes e ErroreDettaglio.
3. Riusare il token fino a expires meno 5 minuti. Sul codice 9 rigenerarlo una sola volta.
4. Eseguire sempre Test prima di Send. Dopo un timeout di Send non ripetere in automatico: segnare l'invio come "esito incerto" e far controllare "Analisi" sul portale in giornata.
5. Per le ricevute, un job giornaliero in serie sulle date mancanti da ieri a 30 giorni fa, con pausa tra le chiamate. Controllare che il file inizi con %PDF-. Tentare le sole date con invii registrati riduce le chiamate, ma non copre gli invii fatti fuori dall'app.
6. Tenere un registro locale degli invii riga per riga: la ricevuta documentata riporta solo il totale delle schedine.
7. Incorporare le tabelle pubbliche e aggiornarle da Download.ashx, che non richiede login (separatore virgola; via WS è il punto e virgola).
8. Per Gestione Appartamenti preferire GestioneAppartamenti_Test/_Send con IdAppartamento int: evita il dubbio sul riempimento del campo a 6 caratteri del FileUnico.
9. Usare come fixture di test le 4 risposte di errore catturate da darkrei08/cron-alloggiati-web, dopo averne controllato la licenza. Prima del rilascio far eseguire all'utente, con le proprie credenziali, un giro GenerateToken, Authentication_Test, Tabella, Test e Ricevuta.

## Incertezze
- Durata del token: il manuale non la dichiara. L'esempio mostra 1 ora e il contratto di provider-lab indica PT1H, ma non ho una misura diretta. Usare expires.
- Limite di schedine per chiamata SOAP: non documentato. Le 1000 righe valgono per il file caricato dal portale.
- Tabella TipoErrore: due repository indipendenti coincidono e uno dichiara il download dal servizio il 23/12/2026. Non l'ho scaricata io, perché serve l'autenticazione.
- Errori reali: le risposte vengono da catture e note di terzi, non da mie chiamate. Le risposte positive e quelle di Send e dei metodi GestioneAppartamenti_* restano basate su manuale e WSDL.
- Codice 100 nella PR doorstep #90: non è nella tabella ufficiale e lo ritengo un valore di fixture, ma non posso escludere un codice non documentato.
- Quale codice (4, 5, 6 o 7) corrisponda a password errata, WSKEY errata o WSKEY invalidata dal cambio password: noto solo dal nome, non osservato.
- Token scaduto: è plausibile il codice 9, osservato però solo con token non valido.
- Ricevuta per un giorno senza invii: un commento nel codice di Mochi-Pocket indica il codice 51, generico. Il testo esatto di ErroreDettaglio non è noto; altri client gestiscono anche un PDF assente o vuoto.
- Finestra dei 30 giorni: non è chiaro se il trentesimo giorno sia incluso. Il manuale WS parla di giorni dalla data, la FAQ di giorni dall'emissione.
- Ora in cui la ricevuta del giorno prima diventa disponibile: non documentata.
- Riempimento del campo ID appartamento a 6 caratteri nel FileUnico: nessuna regola ufficiale. VikBooking usa spazi a destra, provider-lab ipotizza zeri iniziali; verificare con FileUnico_Test.
- Riempimento dei giorni di permanenza a una cifra (05, oppure 5 e spazio): non dichiarato. myguesthouse usa lo zero iniziale, VikBooking lo spazio a destra.
- CR+LF nel WS: il manuale lo prevede per il file. VikBooking invia righe senza CR+LF; la conferma ufficiale manca.
- Caratteri accentati, apostrofi e minuscole in cognome e nome: regole di validazione non documentate. Il manuale chiede solo UTF-8 per il file.
- Comportamento dei metodi GestioneAppartamenti_* o di Send con un utente della categoria sbagliata: non documentato.
- Deduplicazione lato server di invii ripetuti con Send: non documentata.
- Rate limit e blocco dell'account sul WS: non documentati. Il progetto cron-alloggiati-web dice di non aver mai visto un HTTP 429, ma questo non esclude limiti.
- Scadenza temporale della WSKEY: i manuali dicono solo di rigenerarla a ogni cambio password. La PR doorstep #89 parla di 12 mesi, senza fonte ufficiale.
- Termine per soggiorni brevi: il manuale utente dice 6 ore, la home dice all'arrivo stesso. Non ho verificato il testo normativo vigente.
- Il manuale WS è del 24/01/2022: le regole di validazione potrebbero essere cambiate senza aggiornare il documento.
