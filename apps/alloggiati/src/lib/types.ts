/**
 * Tipi scambiati con Rust, allineati al JSON serde dei crate.
 * Un campo `| null` può arrivare nullo; in scrittura si può anche omettere solo
 * se è marcato `?`.
 */

/** Data `aaaa-mm-gg`. */
export type IsoDate = string;
/** Istante UTC ISO 8601, per esempio `2026-12-29T15:00:00Z`. */
export type IsoTimestamp = string;
/** Codice di 9 cifre di un comune o di uno stato. */
export type PlaceCode = string;

/** Codice dell'Italia come stato di nascita e cittadinanza. */
export const ITALY: PlaceCode = "100000100";

// --- errori ----------------------------------------------------------------

export type ErrorKind =
  /** Credenziali rifiutate: aggiornare password e WSKEY. */
  | "credentials"
  | "missingCredentials"
  /** Sincronizzazione sospesa finché non si correggono le credenziali. */
  | "syncPaused"
  | "syncInProgress"
  /** Servizio non raggiungibile: si può riprovare. */
  | "network"
  | "maintenance"
  | "service"
  | "store"
  | "secret"
  | "notFound"
  /** Dati degli ospiti da correggere: vedi `issues`. Nulla è stato inviato. */
  | "validation"
  /** Arrivo già inviato, in parte o con esito incerto. */
  | "notSendable"
  | "invalid"
  | "io"
  | "internal"
  /** Mancano i modelli OCR: proporre `downloadOcrModels`. */
  | "modelsMissing"
  | "ocrDisabled"
  | "ocr"
  /** Foto non leggibile. */
  | "image"
  | "busy"
  | "unsupported"
  /** Nuova versione dell'app non leggibile, non firmata da noi o non installabile. */
  | "update";

export interface UiError {
  kind: ErrorKind;
  /** In italiano, pronto da mostrare. */
  message: string;
  issues: GuestIssue[];
}

// --- account ---------------------------------------------------------------

export type AccountKind = "single" | "apartments";

export interface Account {
  /** 0 per crearne uno nuovo. */
  id: number;
  label: string;
  username: string;
  kind: AccountKind;
  defaultApartment: number | null;
}

export interface CredentialsInput {
  password: string;
  wskey: string;
}

export interface LoginInfo {
  username: string;
  expires: IsoTimestamp;
}

export interface Apartment {
  /** Parte da 0, che è un valore valido: non usare `if (id)`. */
  id: number;
  description: string;
  comune: string;
  province: string;
  address: string;
  owner: string;
}

// --- impostazioni ----------------------------------------------------------

export interface Settings {
  receiptsDir: string | null;
  autoSync: boolean;
  /** 0-23, ora italiana. */
  syncHour: number;
  notifyReceipts: boolean;
  notifyReminders: boolean;
  ntfyTopic: string | null;
  ntfyServer: string;
  ocrEnabled: boolean;
  ollamaEnabled: boolean;
  ollamaUrl: string;
  ollamaModel: string;
  purgeAfterReceipt: boolean;
  /** Solo computer: cerca una volta al giorno se c'è una versione nuova. */
  checkUpdates: boolean;
}

// --- tabelle ---------------------------------------------------------------

export type PlaceKind = "comune" | "state";

export interface Place {
  code: PlaceCode;
  name: string;
  /** Sigla della provincia; `ES` per gli stati. */
  province: string;
  /** Assente se il luogo esiste ancora. */
  endValidity: IsoDate | null;
  kind: PlaceKind;
}

export interface DocType {
  code: string;
  description: string;
}

// --- arrivi ----------------------------------------------------------------

export type GuestType = "single" | "familyHead" | "groupHead" | "familyMember" | "groupMember";
export type Sex = "male" | "female";

export interface DocumentInput {
  docType: string;
  number: string;
  /** Comune se rilasciato in Italia, altrimenti stato. */
  issuePlace: PlaceCode | null;
}

/** Ospite in compilazione: ogni campo può mancare. */
export interface GuestInput {
  guestType: GuestType | null;
  /** La imposta il salvataggio, uguale alla data dell'arrivo. */
  arrival: IsoDate | null;
  nights: number | null;
  surname: string;
  name: string;
  sex: Sex | null;
  birthDate: IsoDate | null;
  /** Solo per i nati in Italia. */
  birthComune: PlaceCode | null;
  /** Se manca si ricava dal comune. */
  birthProvince: string | null;
  birthState: PlaceCode | null;
  citizenship: PlaceCode | null;
  /** Solo per ospite singolo, capo famiglia e capo gruppo. */
  document: DocumentInput | null;
}

export type GuestField =
  | "guestType"
  | "arrival"
  | "nights"
  | "surname"
  | "name"
  | "sex"
  | "birthDate"
  | "birthComune"
  | "birthProvince"
  | "birthState"
  | "citizenship"
  | "documentType"
  | "documentNumber"
  | "documentIssuePlace";

export interface GuestIssue {
  /** Posizione dell'ospite da 0; `null` se riguarda tutto l'elenco. */
  index: number | null;
  field: GuestField | null;
  message: string;
}

export interface ArrivalDraft {
  /** `null` crea un nuovo arrivo. */
  id: number | null;
  accountId: number;
  apartmentId: number | null;
  arrivalDate: IsoDate;
  guests: GuestInput[];
}

export type ArrivalStatus = "draft" | "sent" | "partiallySent" | "uncertain" | "failed";

export interface ArrivalFilter {
  accountId?: number | null;
  /** Vuoto o assente: tutti. */
  statuses?: ArrivalStatus[];
  arrivalFrom?: IsoDate | null;
  arrivalTo?: IsoDate | null;
  /** Giorno di invio, cioè la data della ricevuta. */
  sentOn?: IsoDate | null;
  limit?: number | null;
}

export interface ArrivalSummary {
  id: number;
  accountId: number;
  apartmentId: number | null;
  arrivalDate: IsoDate;
  status: ArrivalStatus;
  createdAt: IsoTimestamp;
  sentAt: IsoTimestamp | null;
  guestCount: number;
  /** "Cognome Nome" del primo ospite. */
  firstGuest: string | null;
  /** Dati degli ospiti cancellati: dopo la ricevuta, o perché non più inviabili. */
  anonymized: boolean;
  /** Non resta nulla da fare: inviato, scartate reinviate o dati già cancellati. */
  settled: boolean;
}

export interface ArrivalDetail extends ArrivalSummary {
  /** Vuoto se `anonymized`. */
  guests: GuestInput[];
  /** Ultima verifica o invio. */
  report: SubmitReport | null;
}

/** `testOnly` verifica soltanto; `testThenSend` invia se la verifica è tutta positiva. */
export type SubmitMode = "testOnly" | "testThenSend";

export interface RowReport {
  index: number;
  ok: boolean;
  message: string | null;
  error: { code: number | null; description: string; detail: string } | null;
}

export interface SubmitReport {
  arrivalId: number;
  at: IsoTimestamp;
  /** `send` solo se l'invio è partito. */
  stage: "test" | "send";
  /** Stato dell'arrivo dopo l'operazione. */
  status: ArrivalStatus;
  allAccepted: boolean;
  /** Vuoto se il servizio non ha dato un esito per riga. */
  rows: RowReport[];
  error: string | null;
  /** Bozza creata con le sole schedine scartate. */
  resubmission: number | null;
}

// --- ricevute, promemoria, registro ----------------------------------------

export type ReceiptState = "downloaded" | "noSubmissions" | "error";

export interface Receipt {
  accountId: number;
  date: IsoDate;
  state: ReceiptState;
  updatedAt: IsoTimestamp;
  /** Il PDF c'è e si può aprire. */
  available: boolean;
}

export interface SyncStatus {
  /** Sospesa: credenziali da correggere. */
  paused: boolean;
  lastAttempt: IsoTimestamp | null;
  lastSuccess: IsoTimestamp | null;
  lastError: string | null;
}

export interface SyncReport {
  accountId: number;
  from: IsoDate;
  to: IsoDate;
  /** Solo i giorni richiesti in questa sincronizzazione. */
  days: {
    date: IsoDate;
    outcome: "downloaded" | "noSubmissions" | "notReady" | "failed";
    message: string | null;
  }[];
  downloaded: number;
  failed: number;
  purged: number;
  /** Falso se il servizio non era raggiungibile. */
  complete: boolean;
}

/** Uno solo tra `report` ed `error` è valorizzato. */
export interface AccountSync {
  accountId: number;
  report: SyncReport | null;
  error: UiError | null;
}

export interface Reminder {
  key: string;
  kind: "draftNotSent" | "uncertainSubmission" | "receiptExpiring" | "receiptMissing";
  accountId: number;
  arrivalId: number | null;
  date: IsoDate;
  message: string;
}

export interface BackgroundReport {
  syncs: AccountSync[];
  /** Promemoria notificati in questo giro. */
  reminders: Reminder[];
  /** Arrivi di cui sono stati cancellati i dati degli ospiti. */
  purged: number;
}

export interface LogEvent {
  id: number | null;
  at: IsoTimestamp;
  accountId: number | null;
  level: "info" | "warning" | "error";
  kind: string;
  message: string;
}

// --- lettura dei documenti -------------------------------------------------

export interface ScanField<T> {
  value: T | null;
  /** Significativi solo se `value` non è nullo. */
  confidence: "guess" | "likely" | "verified";
  source: "mrz" | "fiscalCode" | "ocr" | "vlm";
}

export interface GuestDraft {
  surname: ScanField<string>;
  name: ScanField<string>;
  sex: ScanField<Sex>;
  birthDate: ScanField<IsoDate>;
  birthComune: ScanField<Place>;
  birthState: ScanField<Place>;
  citizenship: ScanField<Place>;
  documentType: ScanField<DocType>;
  documentNumber: ScanField<string>;
  documentIssuePlace: ScanField<Place>;
  documentExpiry: ScanField<IsoDate>;
  /** Campi mancanti o non verificati, da evidenziare. */
  fieldsToCheck: GuestField[];
  warnings: string[];
}

export interface OcrStatus {
  modelsPresent: boolean;
  downloading: boolean;
  modelsDir: string;
  /** Va mostrata vicino al pulsante di scaricamento. */
  attribution: string;
}

export interface OcrProgress {
  file: string;
  /** Da 0. */
  index: number;
  count: number;
  downloaded: number;
  total: number | null;
}

// --- aggiornamento dell'app ------------------------------------------------

export interface UpdateInfo {
  version: string;
  currentVersion: string;
  /** Testo semplice: mai inserirlo come HTML. */
  notes: string | null;
  date: IsoTimestamp | null;
  /** Falso se va scaricata a mano: proporre `openDownloads`. */
  canInstall: boolean;
}

export interface UpdateProgress {
  downloaded: number;
  /** Uguale a `downloaded` quando resta solo da installare. */
  total: number | null;
}

// --- sistema ---------------------------------------------------------------

export interface AppInfo {
  version: string;
  platform: "windows" | "macos" | "linux" | "android" | "ios";
  mobile: boolean;
  /** Oggi in Italia: usarla per "oggi" e "ieri". */
  today: IsoDate;
  dataDir: string | null;
  receiptsDir: string | null;
  /** Archivio o portachiavi non apribili: ogni altro comando darà lo stesso errore. */
  startupError: UiError | null;
}
