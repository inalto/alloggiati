/**
 * Comandi di `src-tauri/src/commands`, uno per funzione.
 *
 * Ogni funzione, se fallisce, lancia un [`UiError`]. Con `VITE_MOCK` (`npm run
 * dev:mock`) risponde `mock.ts` e la UI si prova in un normale browser.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Account,
  AccountSync,
  Apartment,
  AppInfo,
  ArrivalDetail,
  ArrivalDraft,
  ArrivalFilter,
  ArrivalSummary,
  BackgroundReport,
  CredentialsInput,
  DocType,
  GuestDraft,
  GuestInput,
  GuestIssue,
  IsoDate,
  LogEvent,
  LoginInfo,
  OcrProgress,
  OcrStatus,
  Place,
  PlaceCode,
  PlaceKind,
  Receipt,
  Reminder,
  Settings,
  SubmitMode,
  SubmitReport,
  SyncStatus,
  UiError,
  UpdateInfo,
  UpdateProgress,
} from "./types";

export * from "./types";

/** Costante a compilazione avvenuta: `mock.ts` non finisce nell'app vera. */
const MOCK = import.meta.env.VITE_MOCK === "1";
/** Oltre questo lato la lettura riduce comunque la foto. */
const MAX_IMAGE_SIDE = 2000;

/** Qualunque errore nella forma `{ kind, message, issues }`. */
export function toUiError(error: unknown): UiError {
  if (typeof error === "object" && error !== null && "kind" in error && "message" in error) {
    return { issues: [], ...(error as Omit<UiError, "issues">) };
  }
  // Argomenti rifiutati da Tauri o comando mancante: il testo è tecnico, in inglese,
  // e può citare i dati inviati.
  return { kind: "internal", message: "Operazione non riuscita: riprova", issues: [] };
}

async function call<T>(command: string, args?: Record<string, unknown> | Uint8Array): Promise<T> {
  try {
    if (MOCK) {
      const { mockInvoke } = await import("./mock");
      return (await mockInvoke(command, args)) as T;
    }
    return await invoke<T>(command, args);
  } catch (error) {
    throw toUiError(error);
  }
}

async function on<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  if (MOCK) {
    const { mockListen } = await import("./mock");
    return mockListen(event, handler as (payload: unknown) => void);
  }
  return listen<T>(event, ({ payload }) => handler(payload));
}

// --- account ---------------------------------------------------------------

export const listAccounts = () => call<Account[]>("list_accounts");

/** Con `id: 0` crea l'account e le credenziali sono obbligatorie. */
export const saveAccount = (account: Account, credentials: CredentialsInput | null = null) =>
  call<Account>("save_account", { account, credentials });

/** Elimina anche arrivi e credenziali; i PDF restano. `false` se non esisteva. */
export const deleteAccount = (accountId: number) => call<boolean>("delete_account", { accountId });

/** Prova l'accesso al servizio reale con le credenziali salvate. */
export const loginCheck = (accountId: number) => call<LoginInfo>("login_check", { accountId });

/** Ultimo elenco scaricato, senza rete. */
export const listApartments = (accountId: number) =>
  call<Apartment[]>("list_apartments", { accountId });

export const refreshApartments = (accountId: number) =>
  call<Apartment[]>("refresh_apartments", { accountId });

// --- impostazioni ----------------------------------------------------------

export const getSettings = () => call<Settings>("get_settings");

/** Restituisce le impostazioni salvate, ripulite dagli spazi. */
export const saveSettings = (settings: Settings) => call<Settings>("save_settings", { settings });

/**
 * Solo computer. La finestra è di Rust, che salva la scelta; `null` se l'utente annulla.
 * `saveSettings` ignora `receiptsDir`: la cartella si cambia solo da qui.
 */
export const pickReceiptsDir = () => call<Settings | null>("pick_receipts_dir");

/** Torna alla cartella predefinita. */
export const resetReceiptsDir = () => call<Settings>("reset_receipts_dir");

/** Sul telefono è sempre `false`. */
export const getAutostart = () => call<boolean>("get_autostart");

export const setAutostart = (enabled: boolean) => call<null>("set_autostart", { enabled });

// --- tabelle ---------------------------------------------------------------

/** Per il comune di nascita passare in `validOn` la data di nascita. */
export const searchPlaces = (
  query: string,
  options: { kind?: PlaceKind; validOn?: IsoDate | null; limit?: number } = {},
) => call<Place[]>("search_places", { query, ...options });

export const getPlace = (code: PlaceCode) => call<Place | null>("get_place", { code });

/** I più comuni per primi. */
export const documentTypes = () => call<DocType[]>("document_types");

// --- arrivi ----------------------------------------------------------------

/** Salva anche una bozza incompleta e ne restituisce l'id. */
export const saveDraft = (draft: ArrivalDraft) => call<number>("save_draft", { draft });

export const getArrival = (arrivalId: number) => call<ArrivalDetail>("get_arrival", { arrivalId });

/** Con `open` solo gli arrivi su cui resta qualcosa da fare (`settled` falso). */
export const listArrivals = (filter: ArrivalFilter = {}, open = false) =>
  call<ArrivalSummary[]>("list_arrivals", { filter, open });

/** Solo bozze e rifiutati: gli altri danno `notSendable` e restano nello storico. */
export const deleteArrival = (arrivalId: number) => call<boolean>("delete_arrival", { arrivalId });

/** Controllo locale senza salvare; elenco vuoto se è tutto a posto. */
export const checkGuests = (arrivalDate: IsoDate, guests: GuestInput[]) =>
  call<GuestIssue[]>("check_guests", { arrivalDate, guests });

/** L'arrivo va prima salvato con `saveDraft`. Non ripetere mai in automatico. */
export const submitArrival = (arrivalId: number, mode: SubmitMode) =>
  call<SubmitReport>("submit_arrival", { arrivalId, mode });

/** Dopo il controllo sul portale: `sent` se le schedine risultano acquisite. */
export const resolveUncertain = (arrivalId: number, sent: boolean) =>
  call<null>("resolve_uncertain", { arrivalId, sent });

/** Crea (o ritrova) la bozza con le sole schedine scartate e ne restituisce l'id. */
export const draftFromRejected = (arrivalId: number) =>
  call<number>("draft_from_rejected", { arrivalId });

// --- ricevute --------------------------------------------------------------

export const listReceipts = (accountId: number) => call<Receipt[]>("list_receipts", { accountId });

/** Senza `accountId` sincronizza tutti gli account. Gli errori sono nei singoli elementi. */
export const syncNow = (accountId: number | null = null) =>
  call<AccountSync[]>("sync_now", { accountId });

export const syncStatus = (accountId: number) => call<SyncStatus>("sync_status", { accountId });

/** Solo computer: sul telefono dà `unsupported`, usare `readReceipt`. */
export const openReceipt = (accountId: number, date: IsoDate) =>
  call<null>("open_receipt", { accountId, date });

/** Contenuto del PDF. */
export const readReceipt = (accountId: number, date: IsoDate) =>
  call<ArrayBuffer>("read_receipt", { accountId, date });

/** Solo computer. */
export const openReceiptsDir = () => call<null>("open_receipts_dir");

// --- lettura dei documenti -------------------------------------------------

/**
 * Legge un documento da una foto già passata da `preparePhoto`. Può richiedere alcuni
 * secondi, minuti con Ollama.
 */
export const scanDocument = async (photo: Blob) =>
  call<GuestDraft>("scan_document", new Uint8Array(await photo.arrayBuffer()));

/**
 * Elimina gli scatti che la WebView di Android lascia su disco. Va chiamato appena la
 * foto è in memoria o se lo scatto viene annullato; altrove non fa nulla.
 */
export const discardCaptures = () => call<null>("discard_captures");

export const ocrStatus = () => call<OcrStatus>("ocr_status");

/** Circa 12 MB; l'avanzamento arriva a `onOcrProgress`. */
export const downloadOcrModels = () => call<null>("download_ocr_models");

export const deleteOcrModels = () => call<null>("delete_ocr_models");

/** Prova anche valori non ancora salvati. Un modello cloud dà errore. */
export const ollamaAvailable = (url: string, model: string) =>
  call<boolean>("ollama_available", { url, model });

// --- sistema ---------------------------------------------------------------

export const appInfo = () => call<AppInfo>("app_info");

/** Apre il portale Alloggiati Web nel browser. */
export const openPortal = () => call<null>("open_portal");

/** Promemoria attivi, dai più urgenti. */
export const listReminders = () => call<Reminder[]>("list_reminders");

/** Registro attività, dalla voce più recente. */
export const listEvents = (limit?: number) => call<LogEvent[]>("list_events", { limit });

/** Sul telefono va chiamato all'avvio e al ritorno in primo piano. */
export const runDueTasks = () => call<BackgroundReport>("run_due_tasks");

export const notificationsPermitted = () => call<boolean>("notifications_permitted");

/** Mostra la richiesta di sistema se serve; `false` se negato. */
export const requestNotifications = () => call<boolean>("request_notifications");

// --- aggiornamento dell'app ------------------------------------------------

/** `null` se la versione in uso è la più recente, e sempre sul telefono. */
export const updateCheck = () => call<UpdateInfo | null>("update_check");

/**
 * Solo computer. Scarica, installa e riavvia: se riesce l'app si chiude e la risposta non
 * arriva. L'avanzamento arriva a `onUpdateProgress`.
 */
export const updateInstall = () => call<null>("update_install");

/** Apre nel browser la pagina dell'ultima versione. */
export const openDownloads = () => call<null>("open_downloads");

// --- eventi ----------------------------------------------------------------

/** Restituisce la funzione per smettere di ascoltare. */
export const onOcrProgress = (handler: (progress: OcrProgress) => void) =>
  on("ocr-models-progress", handler);

/** Dopo ogni sincronizzazione, anche dal menu di sistema, e a ogni nuovo promemoria notificato. */
export const onBackgroundUpdated = (handler: (report: BackgroundReport) => void) =>
  on("background-updated", handler);

/** Il controllo automatico ha trovato una versione nuova. */
export const onUpdateAvailable = (handler: (info: UpdateInfo) => void) =>
  on("update-available", handler);

export const onUpdateProgress = (handler: (progress: UpdateProgress) => void) =>
  on("update-progress", handler);

// --- immagini --------------------------------------------------------------

/**
 * Riduce la foto e la converte in JPEG, solo in memoria. Alleggerisce il
 * passaggio a Rust (su Android i byte viaggiano come testo) e converte i formati
 * che il sistema sa aprire ma Rust no, come HEIC su iPhone. Il risultato non dipende
 * più dal file di partenza, che si può eliminare.
 */
export async function preparePhoto(photo: Blob): Promise<Blob> {
  try {
    const bitmap = await createImageBitmap(photo, { imageOrientation: "from-image" });
    const scale = Math.min(1, MAX_IMAGE_SIDE / Math.max(bitmap.width, bitmap.height));
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(bitmap.width * scale);
    canvas.height = Math.round(bitmap.height * scale);
    const context = canvas.getContext("2d");
    if (context) {
      context.imageSmoothingQuality = "high";
      context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    }
    bitmap.close();
    const jpeg = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/jpeg", 0.92));
    if (context && jpeg) return jpeg;
  } catch {
    // Formato che la WebView non apre: decide Rust, con un messaggio chiaro.
  }
  return new Blob([await photo.arrayBuffer()], { type: photo.type });
}
