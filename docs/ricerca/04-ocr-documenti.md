# Estrazione locale dei dati da documenti d'identità (stato al 29/12/2026)

Versioni e licenze vengono da crates.io, Hugging Face e repository ufficiali. Non ho eseguito nessun motore OCR o VLM: accuratezza e velocità restano da misurare.

## 0. Cosa serve alla schedina

Tracciato ufficiale, 168 caratteri più CR+LF tranne l'ultima riga ([CREAFILE.pdf](https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Download/Manuali/CREAFILE.pdf)). Posizioni 0-based come nel manuale:

| Campo | Posizioni | Lunghezza |
|---|---|---|
| Tipo alloggiato | 0-1 | 2 |
| Data arrivo gg/mm/aaaa | 2-11 | 10 |
| Giorni di permanenza (max 30) | 12-13 | 2 |
| Cognome | 14-63 | 50 |
| Nome | 64-93 | 30 |
| Sesso (1=M, 2=F) | 94 | 1 |
| Data di nascita | 95-104 | 10 |
| Comune di nascita (solo Italia) | 105-113 | 9 |
| Provincia di nascita (solo Italia) | 114-115 | 2 |
| Stato di nascita | 116-124 | 9 |
| Cittadinanza | 125-133 | 9 |
| Tipo documento | 134-138 | 5 |
| Numero documento | 139-158 | 20 |
| Luogo di rilascio (comune se in Italia, altrimenti stato) | 159-167 | 9 |

Il manuale è del 2013. Per i tipi 19-20 (familiari e membri di gruppo) i tre campi documento sono 34 spazi.

Le tabelle Comuni, Stati, Documenti e Tipo Alloggiato sono pubbliche, senza login: [Tabelle.aspx](https://alloggiatiweb.poliziadistato.it/PortaleAlloggiati/Tabelle.aspx) (link `ashx/Download.ashx?ID=0..3&N=COMUNI|STATI|DOCUMENTI|TIPO_ALLOGGIATO`). Non le ho scaricate.

## 1. Cosa c'è in ogni documento

### CIE italiana
- **Stampato** ([Ministero](https://www.cartaidentita.interno.gov.it/en/cie/cie-features/), [it.wikipedia](https://it.wikipedia.org/wiki/Carta_d'identit%C3%A0_elettronica_italiana), [en.wikipedia](https://en.wikipedia.org/wiki/Italian_identity_card)):
  - Fronte: numero (es. CA00000AA), comune o consolato di rilascio, cognome, nome, luogo e data di nascita, sesso, statura, cittadinanza, emissione, scadenza, CAN.
  - Retro: codice fiscale in chiaro e a barre (**Code 39**), estremi dell'atto di nascita, residenza, MRZ.
- **MRZ** TD1, 3 righe da 30. Facsimile ministeriale riportato da [nonimo.ai](https://nonimo.ai/it/risorse/guide/numero-carta-d-identita/); ho ricalcolato i check digit e tornano tutti:
```
C<ITACA00000AA4<<<<<<<<<<<<<<<
6412308F2212304ITA<<<<<<<<<<<0
ROSSI<<BIANCA<<<<<<<<<<<<<<<<<
```
  - Riga 1: tipo `C<`, emittente `ITA`, numero in pos. 6-14 (1-based), check in pos. 15, opzionali vuoti.
  - Riga 2: nascita AAMMGG (1-6) e check (7), sesso (8), scadenza (9-14) e check (15), cittadinanza (16-18), opzionali (19-29), check composito (30).
  - Riga 3: `COGNOME<<NOMI`.
- **Non sono nella MRZ**: luogo di nascita, luogo di rilascio, codice fiscale (nel facsimile).
- Nella MRZ i nomi possono essere troncati a 30 caratteri e non hanno accenti o apostrofi. Conviene confrontarli con il fronte.

### Codice fiscale ([en.wikipedia](https://en.wikipedia.org/wiki/Italian_fiscal_code), [brochure AdE](https://www.agenziaentrate.gov.it/portale/documents/20143/233505/BrochureCF_Cittadini.pdf/a92a77e5-0427-ef5f-541a-3f07cdceb2a5))
Posizioni 1-based:
- 1-3 cognome, 4-6 nome, 7-8 anno.
- 9 mese: `A B C D E H L M P R S T` = gennaio-dicembre.
- 10-11 giorno; per le donne giorno+40, quindi >40 significa F.
- **12-15 codice Belfiore** del comune di nascita; `Z###` significa stato estero.
- 16 carattere di controllo.
- **Omocodia**: nelle posizioni numeriche (7, 8, 10, 11, 13, 14, 15) le cifre 0-9 possono diventare `LMNPQRSTUV`. Vanno riconvertite prima del parsing; il controllo si calcola invece sulla stringa così come stampata.
- Il secolo si prende dalla data MRZ (a sua volta disambiguata con la scadenza).

Tabelle di decodifica:
- Comuni: [ANPR_archivio_comuni.csv](https://www.anagrafenazionale.interno.it/wp-content/uploads/ANPR_archivio_comuni.csv), ultima modifica 12/12/2026. Colonne `CODCATASTALE, DENOMINAZIONE_IT, SIGLAPROVINCIA, DATAISTITUZIONE, DATACESSAZIONE, CODISTAT`. Scegliere il record valido alla data di nascita (es. A001 era ABANO e poi ABANO TERME).
- Stati: [tabella_2_statiesteri.xlsx](https://www.anagrafenazionale.interno.it/wp-content/uploads/tabella_2_statiesteri.xlsx). La colonna `CODAT` è il codice Z (USA = Z404); c'è anche l'ISO alpha-3, utile per la cittadinanza MRZ.
- Serve un mapping Belfiore → nome + provincia → codice a 9 cifre della tabella Alloggiati.

### Altri documenti
| Documento | Fonte deterministica | Da OCR o a mano |
|---|---|---|
| Passaporto (TD3, 2x44) | cognome, nome, numero, cittadinanza, nascita, sesso, stato emittente | luogo/stato di nascita; per gli italiani anche l'autorità di rilascio |
| Carta d'identità UE (TD1) | come sopra | luogo/stato di nascita |
| Carta cartacea italiana | nessuna MRZ | tutto |
| Patente | nessuna MRZ | tutto; sesso e cittadinanza in genere non stampati |

Per un documento estero lo stato emittente della MRZ (riga 1) dà direttamente il luogo di rilascio. Attenzione ai codici non ISO, per esempio `D<<` per la Germania.

**Carta cartacea**: dal 3/8/2026 non vale per l'espatrio. Il D.L. 108/2026 la mantiene fino al 31/1/2027 solo per un elenco di usi che, secondo le fonti trovate, non cita le strutture ricettive ([lavocedigitale](https://lavocedigitale.it/tecnologia/carta-identita-cartacea-valida-fino-31-gennaio-2027), [prefettura](https://prefettura.interno.gov.it/it/prefetture/trento/notizie/decreto-legge-n-108-26-giugno-2026)). Manca un mese: non vale investirci.

## 2. OCR

### Rust puro: ocrs + rten
- [`ocrs` 0.14.0 e `rten` 0.28.0](https://github.com/robertknight/ocrs), 08/11/2026, MIT OR Apache-2.0. Nessuna dipendenza C++, quindi la cross-compilazione è la più semplice.
- Modelli: [detection](https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx) 2,50 MB e [recognition](https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx) 9,71 MB.
- I pesi sono **CC-BY-SA 4.0** ([HF](https://huggingface.co/robertknight/ocrs)): attribuzione e share-alike se li ridistribuite.
- Solo alfabeto latino. Ha `allowed_chars` in `OcrEngineParams`, utile per limitare a `A-Z0-9<`. La resa su OCR-B e accenti italiani va provata.

### PaddleOCR via ONNX
- **PP-OCRv6** è uscito a giugno 2026, Apache-2.0, 50 lingue. Il dizionario del modello small contiene le maiuscole accentate italiane e `<`.

| Taglia | det | rec |
|---|---|---|
| tiny | 1,8 MB | 4,5 MB |
| small | 9,9 MB | 21,2 MB |
| medium | 62 MB | 77 MB |

  - Download: [small det](https://github.com/GreatV/oar-ocr/releases/download/v0.7.0/pp-ocrv6_small_det.onnx), [small rec](https://github.com/GreatV/oar-ocr/releases/download/v0.7.0/pp-ocrv6_small_rec.onnx), [dizionario](https://github.com/GreatV/oar-ocr/releases/download/v0.7.0/ppocrv6_dict.txt), oppure [HF PaddlePaddle](https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx).
- Alternativa: [latin PP-OCRv5 mobile rec](https://huggingface.co/PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx), 8,0 MB, Apache-2.0.
- Crate:
  - [`oar-ocr` 0.12.0](https://github.com/greatv/oar-ocr) (17/12/2026, Apache-2.0, MSRV 1.95, fissa `ort =2.0.0-rc.15`): la più attiva.
  - `paddle-ocr-rs` 0.6.1: ferma ad agosto 2025.
  - `ocr-rs` 2.4.1 (backend MNN, Apache-2.0) e `rusto-rs` 0.4.1 (MIT).
  - Un crate chiamato `rapidocr` non esiste su crates.io.
- [`ort` 2.0.0-rc.15](https://github.com/pykeio/ort) (MIT/Apache, ONNX Runtime 1.31). Binari precompilati ([dist.tsv](https://raw.githubusercontent.com/pykeio/ort/main/ort-sys/build/download/dist.tsv), [note](https://raw.githubusercontent.com/pykeio/ort/main/docs/core/platform.tsx)):
  - Ci sono per Windows x64/arm64, Linux x64/arm64, macOS **arm64**, iOS arm64 e simulatore, Android arm64/x64.
  - **Mancano** per macOS Intel e Android armv7.
  - Requisiti: Linux glibc ≥ 2.39, macOS ≥ 13.4, iOS ≥ 15.1, Android API 24.

### Tesseract
- Crate: `leptess` 0.18.2 (MIT, richiede librerie di sistema o vcpkg), `tesseract` 0.16.1 (MIT), [`tesseract-rs` 0.6.1](https://github.com/cafercangundogdu/tesseract-rs) (MIT, può compilare i sorgenti; dichiara Android, non iOS). Esiste il port puro Rust `tesseroxide` 0.1.0, appena nato.
- `mrz.traineddata`: [Doubango](https://github.com/DoubangoTelecom/tesseractMRZ), BSD-3, [fast](https://raw.githubusercontent.com/DoubangoTelecom/tesseractMRZ/master/tessdata_fast/mrz.traineddata) 1,45 MB, [best](https://raw.githubusercontent.com/DoubangoTelecom/tesseractMRZ/master/tessdata_best/mrz.traineddata) 11,4 MB (repo fermo al 2020).
- `ocrb.traineddata`: [Shreeshrii](https://github.com/Shreeshrii/tessdata_ocrb), Apache-2.0.
- Italiano: [`ita` fast](https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/main/ita.traineddata) 2,7 MB, best 8,9 MB.

### API native
| API | Da Rust | Note |
|---|---|---|
| [Windows.Media.Ocr](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine) | `windows` 0.101.0 | Da Windows 10; le lingue disponibili dipendono dal dispositivo (`AvailableRecognizerLanguages`) |
| [Apple Vision](https://developer.apple.com/documentation/vision/recognizing-text-in-images) | `objc2-vision` 0.3.2 (Zlib/Apache/MIT) | macOS e iOS; per la MRZ disattivare `usesLanguageCorrection` |
| [ML Kit v2](https://developers.google.com/ml-kit/vision/text-recognition/v2/android) | plugin Tauri in Kotlin | Bundled `com.google.mlkit:text-recognition:16.0.1`, circa +4 MB per architettura, API 23+; unbundled circa 260 KB |

- ML Kit elabora on-device ma l'SDK [invia a Google metriche diagnostiche e d'uso](https://developers.google.com/ml-kit/android-data-disclosure), da dichiarare nel Play Data safety.
- Non ho trovato un plugin Tauri maturo che copra tutte le piattaforme. `tauri-plugin-text-recognition` non è pubblicato e copre solo Android; `uni-ocr` 0.1.5 copre il desktop (Windows, Vision, Tesseract) ed è fermo a giugno 2025.

## 3. MRZ, codice a barre e codice fiscale in Rust
| Crate | Versione / licenza | Nota |
|---|---|---|
| [`mrz`](https://github.com/ruledicaprio/SynthPass) | 0.9.1, MIT, MSRV 1.82 | TD1/TD2/TD3/MRV, check digit per campo, `find_and_parse` con riparazione verificata. Progetto giovane (1 stella): fissare la versione |
| `mrtd` | 0.5.2, MIT/Apache | Più vecchia (2024), più scaricata |
| `mrz-parser` | 0.3.5, MIT/Apache | MSRV 1.92 |
| `cie-mrz` | 0.1.0, MIT/Apache | 14/12/2026 |
| `rxing` | 0.9.4, Apache-2.0 | Legge il Code 39 del CF |
| `codicefiscale` | 0.1.1, MIT | Gestisce l'omocodia, nuova |
| `codice_fiscale` | 0.4.1, MIT | 2023 |

I check digit non vedono gli scambi tra caratteri con lo stesso valore mod 10 (per esempio K, `<`, 0, A, U). Nome, cognome, cittadinanza e sesso non sono protetti nella TD1. Serve sempre la conferma dell'utente. Il confronto incrociato CF ↔ MRZ (data, sesso, consonanti del nome) intercetta molti errori.

## 4. VLM locali (livello 3)
Dimensioni dei file GGUF da Hugging Face, modello + proiettore `mmproj`:

| Modello | File | Totale circa | Licenza |
|---|---|---|---|
| [Qwen3.5-0.8B](https://huggingface.co/ggml-org/Qwen3.5-0.8B-GGUF) | Q8 834 MB + mmproj Q8 116 MB | 0,95 GB | Apache-2.0 |
| [Qwen3.5-2B](https://huggingface.co/unsloth/Qwen3.5-2B-GGUF) | Q4_K_M 1281 + F16 668 | 1,95 GB | Apache-2.0 |
| [Qwen3.5-4B](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF) | Q4_K_M 2741 + F16 672 | 3,4 GB | Apache-2.0 |
| [MiniCPM-V-4.7-1B](https://huggingface.co/openbmb/MiniCPM-V-4.7-1B-gguf) (10/2026) | Q4_K_M 672 + F16 1110 (o 4x 901) | 1,6-1,8 GB | Apache-2.0 |
| [PaddleOCR-VL-1.8](https://huggingface.co/PaddlePaddle/PaddleOCR-VL-1.8-GGUF) | 936 + 882 | 1,8 GB | Apache-2.0 |
| [GLM-OCR](https://huggingface.co/ggml-org/GLM-OCR-GGUF) | Q8 950 + 484 | 1,4 GB | non dichiarata nel repo GGUF |
| [Qwen3-VL-2B](https://huggingface.co/Qwen/Qwen3-VL-2B-Instruct-GGUF) | Q4_K_M 1107 + Q8 445 | 1,55 GB | Apache-2.0 |
| [SmolVLM2-500M](https://huggingface.co/ggml-org/SmolVLM2-500M-Video-Instruct-GGUF) | Q8 437 + 109 | 0,55 GB | Apache-2.0 |
| [SmolVLM2-2.2B](https://huggingface.co/ggml-org/SmolVLM2-2.2B-Instruct-GGUF) | Q4_K_M 1113 + Q8 593 | 1,7 GB | Apache-2.0 |
| [Gemma 4 E2B QAT](https://huggingface.co/google/gemma-4-E2B-it-qat-q4_0-gguf) | 3350 + 987 | 4,3 GB | Apache-2.0 |
| [LFM2.5-VL-450M](https://huggingface.co/LiquidAI/LFM2.5-VL-450M-GGUF) | Q4_K_M 229 + Q8 103 | 0,33 GB | LFM 1.0, soglia commerciale 10 M$; italiano non tra le lingue dichiarate |
| [Moondream2](https://huggingface.co/ggml-org/moondream2-20250414-GGUF) | F16 2840 + 910 | 3,75 GB | Apache-2.0 |

- Gemma 3n è superato da Gemma 4. Non ho verificato Florence-2 e PaliGemma, e non li consiglio per estrazione JSON in italiano.
- **RAM** (mia stima, non misurata): file + 0,5-1,5 GB per contesto e buffer immagine. Quindi 8 GB di sistema per i modelli da 1-2 GB.
- **Velocità su CPU**: non ho trovato benchmark affidabili di latenza immagine. Va misurata; mettere in conto da alcuni secondi a decine di secondi (stima).
- **Runtime**:
  - [`llama-cpp-2` 0.1.161](https://github.com/utilityai/llama-cpp-rs) (MIT/Apache), feature `mtmd`, `metal`, `vulkan`, `llguidance` (utile per forzare il JSON). llama.cpp [documenta il multimodale](https://github.com/ggml-org/llama.cpp/blob/master/docs/multimodal.md) per SmolVLM, Qwen2/2.5-VL, Gemma 3/4, Moondream2 e altri.
  - [`mistralrs` 0.8.1](https://github.com/EricLBuehler/mistral.rs) (MIT), `candle-core` 0.11.1 (MIT/Apache), `oar-ocr-vl` (candle).
  - Ollama opzionale con `ollama-rs` 0.3.7; [`qwen3.5:0.8b`](https://ollama.com/library/qwen3.5/tags) pesa 1,2-1,3 GB, `2b` 2,7-3,1 GB.
- **Android/iOS**: tecnicamente possibile (MiniCPM-V 4.7 dichiara [supporto iOS e Android](https://huggingface.co/openbmb/MiniCPM-V-4.7-1B)), ma peso, memoria e batteria lo sconsigliano nella prima versione.

## 5. NFC (CIE e passaporto)
- Serve PACE (CAN) o BAC (MRZ), secure messaging e parsing LDS.
- Esistono [`cie-rs`/`cie-emrtd` 0.1.0](https://github.com/zyphelabs/cie-rs) (14/12/2026, MIT/Apache): senza audit, documentato per PC/SC, con trasporto APDU personalizzabile. E [`dmrtd` 0.3.5](https://github.com/wearekesk/identity-crates) (MIT/Apache, MSRV 1.92).
- [`tauri-plugin-nfc` 2.4.2](https://github.com/tauri-apps/plugins-workspace/tree/v2/plugins/nfc) legge e scrive tag su Android/iOS. Per gli APDU ISO 7816 servirebbe un plugin nativo proprio.
- Verdetto: fattibile ma rimandare. DG1 ripete la MRZ; non ho verificato che il chip CIE dia luogo di nascita e di rilascio. La foto del retro con MRZ e CF copre quasi tutto.

## Nota sui file salvati
Per leggere le colonne ho salvato la tabella pubblica ANPR degli stati in `C:\Users\alain\AppData\Local\Temp\claude\s\164452227223\scratchpad\dl-anpr\stati.xlsx` e la pagina delle tabelle in `...\scratchpad\dl-anpr\x.txt`. WebFetch ha salvato da sé il PDF CREAFILE. Sono dati di riferimento, senza dati personali.

## Raccomandazione
Procedere a livelli, con un trait `OcrBackend` comune e la conferma dell'utente sempre obbligatoria.

**Livello 1 (deterministico, tutte le piattaforme, da fare subito)**
- Foto del retro CIE: MRZ con il crate `mrz` 0.9.1, Code 39 con `rxing` 0.9.4, decodifica del CF (modulo proprio di poche righe o `codicefiscale`).
- Belfiore → comune/stato con le tabelle ANPR incluse nell'app, poi mapping sui codici delle tabelle Alloggiati.
- Passaporti e carte UE: solo MRZ.
- Controlli incrociati CF ↔ MRZ, con i campi non verificabili evidenziati.
- Il luogo di rilascio non è nella MRZ: per i documenti esteri usare lo stato emittente; per la CIE leggere "COMUNE DI ..." dal fronte (OCR mirato con fuzzy match, `strsim`) o farlo scegliere.

**Motore OCR per i livelli 1 e 2**
- Apple Vision su iOS e macOS (`objc2-vision`), che copre anche i Mac Intel.
- ML Kit bundled su Android (plugin Kotlin), dichiarando la telemetria diagnostica.
- Windows e Linux: `oar-ocr` 0.12.0 con PP-OCRv6 small (circa 31 MB, Apache-2.0). Accettare i requisiti di `ort`, in particolare glibc ≥ 2.39.
- Ripiego Rust puro: `ocrs` 0.14.0 (circa 12 MB, pesi CC-BY-SA 4.0), per chi vuole un solo backend senza C++.
- Prima di scegliere, provare `ocrs` e PP-OCRv6 sulla MRZ con un set di facsimili. Tesseract non serve, salvo fallimento di entrambi.

**Livello 2 (OCR full-text + euristiche)**
- Fronte CIE, patente, luogo di nascita dei passaporti e (bassa priorità) carta cartacea.
- Correggere la prospettiva (`imageproc` 0.27.0), usare template ancorati alle etichette e fare fuzzy match contro le tabelle ufficiali.

**Livello 3 (VLM, opzionale e solo desktop)**
- Disattivato di default, con modello scaricato su richiesta.
- Partire da Qwen3.5-2B Q4_K_M (circa 1,95 GB), provare Qwen3.5-0.8B per PC deboli e MiniCPM-V-4.7-1B come confronto.
- `llama-cpp-2` con `mtmd` e output JSON vincolato; Ollama come alternativa esterna.
- Il VLM non deve mai sovrascrivere campi verificati dalla MRZ.

**NFC**: fuori dalla prima versione.

**Privacy**: elaborare le immagini in memoria, non salvarle e non inviarle in rete.

## Incertezze
- Nessun motore OCR o VLM è stato eseguito: accuratezza su MRZ/OCR-B e documenti italiani, RAM e latenza su CPU sono da misurare. Le cifre di RAM e tempi sono mie stime.
- Layout MRZ della CIE verificato su un facsimile ministeriale riportato da un sito terzo (nonimo.ai), con check digit ricalcolati. Non ho la specifica ufficiale italiana né ho verificato che i dati opzionali siano sempre vuoti.
- Codici documento (IDENT, IDELE o IDETC, PASOR, PATEN ecc.) non verificati sulla tabella ufficiale: le guide terze sono discordanti. Scaricare la tabella DOCUMENTI da Tabelle.aspx prima di codificarli. Lo stesso vale per il significato dei codici tipo alloggiato 16-20.
- Il tracciato record viene da un manuale del 2013 ancora pubblicato: non ho verificato se esistano versioni successive o differenze nel web service.
- Campi di patente e carta cartacea (assenza di sesso e cittadinanza sulla patente, assenza del sesso sulla carta cartacea) non verificati su fonte primaria: la pagina EUR-Lex della direttiva 2006/126 è risultata vuota.
- Validità della carta cartacea nelle strutture ricettive dopo il 3/8/2026: il testo del D.L. 108/2026 e della legge di conversione non è stato letto integralmente; mi baso su pagine di terzi.
- Struttura e tabelle del codice fiscale: la pagina informativa dell'Agenzia delle Entrate tentata dava 404 e il DM 23/12/1976 non è stato letto. Mi baso su fonti secondarie e conoscenza consolidata.
- Licenza del CSV ANPR comuni e della tabella stati non trovata sul sito ANPR (la licenza CC0 di italia/anpr-opendata riguarda quel repository, non questi file). Verificare prima di includerli nell'app.
- Supporto di it-IT in Apple Vision sulle versioni attuali e lingue OCR di Windows sui singoli PC vanno controllati a runtime. Non ho verificato se Windows.Media.Ocr richieda package identity.
- La compilazione di ocrs, ort/oar-ocr e llama-cpp-2 per ciascun target (specie iOS e Android) non è stata provata.
- Non ho verificato che il chip della CIE esponga luogo di nascita o di rilascio (DG11/DG12), né i requisiti CoreNFC di iOS.
- Non ho verificato le regole del Garante privacy sulla conservazione delle immagini dei documenti: la scelta di non salvarle è prudenziale.
