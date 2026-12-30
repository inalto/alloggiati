/**
 * Finto backend in memoria per `npm run dev:mock`. Persone e documenti sono
 * inventati; i codici dei luoghi sono quelli ufficiali.
 *
 * Per provare i casi particolari, nel cognome del primo ospite:
 * `SCARTATO` riga rifiutata in verifica, `PARZIALE` invio parziale,
 * `INCERTO` esito sconosciuto, `RETE` servizio irraggiungibile.
 *
 * Per l'aggiornamento dell'app, `localStorage["mock-update"]` prima di ricaricare:
 * `available` c'è una versione nuova, `manual` da scaricare a mano, `broken` c'è ma non si
 * installa, `offline` controllo non riuscito. Altrimenti l'app è aggiornata.
 */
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
  ErrorKind,
  GuestDraft,
  GuestField,
  GuestInput,
  GuestIssue,
  LogEvent,
  OcrProgress,
  Place,
  PlaceKind,
  Receipt,
  Reminder,
  RowReport,
  ScanField,
  Settings,
  SubmitMode,
  SubmitReport,
  SyncStatus,
  UiError,
  UpdateInfo,
  UpdateProgress,
} from "./types";
import { ITALY } from "./types";

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const clone = <T>(value: T): T => structuredClone(value);
const now = () => new Date().toISOString();

function fail(kind: ErrorKind, message: string, issues: GuestIssue[] = []): never {
  throw { kind, message, issues } satisfies UiError;
}

/** Data italiana, `offset` giorni da oggi. */
function day(offset = 0): string {
  const today = new Intl.DateTimeFormat("en-CA", { timeZone: "Europe/Rome" }).format(new Date());
  const date = new Date(`${today}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + offset);
  return date.toISOString().slice(0, 10);
}

const italian = (date: string) => date.split("-").reverse().join("/");

const comune = (code: string, name: string, province: string, endValidity: string | null = null) =>
  ({ code, name, province, endValidity, kind: "comune" }) satisfies Place;
const state = (code: string, name: string) =>
  ({ code, name, province: "ES", endValidity: null, kind: "state" }) satisfies Place;

const ROMA = comune("412058091", "ROMA", "RM");
const ITALIA = state(ITALY, "ITALIA");
const PLACES: Place[] = [
  ROMA,
  comune("403015146", "MILANO", "MI"),
  comune("415063049", "NAPOLI", "NA"),
  comune("401001272", "TORINO", "TO"),
  comune("409048017", "FIRENZE", "FI"),
  comune("408037006", "BOLOGNA", "BO"),
  comune("416072006", "BARI", "BA"),
  comune("405024086", "ROMANO D'EZZELINO", "VI"),
  comune("403016183", "ROMANO DI LOMBARDIA", "BG"),
  ITALIA,
  state("100000215", "FRANCIA"),
  state("100000216", "GERMANIA"),
  state("100000219", "REGNO UNITO"),
  state("100000235", "ROMANIA"),
  state("100000239", "SPAGNA"),
  state("100000536", "STATI UNITI D'AMERICA"),
  state("100000241", "SVIZZERA"),
];

const DOC_TYPES: DocType[] = [
  { code: "IDELE", description: "CARTA IDENTITA' ELETTRONICA" },
  { code: "IDENT", description: "CARTA DI IDENTITA'" },
  { code: "PASOR", description: "PASSAPORTO ORDINARIO" },
  { code: "PATEN", description: "PATENTE DI GUIDA" },
  { code: "CERID", description: "CERTIFICATO D'IDENTITA'" },
  { code: "PATNA", description: "PATENTE NAUTICA" },
];

const APARTMENTS: Apartment[] = [
  {
    id: 0,
    description: "CASA DEL MARE INT. 1",
    comune: "BARI",
    province: "BA",
    address: "VIA DELLE PROVE 1",
    owner: "ESEMPIO ANNA",
  },
  {
    id: 1,
    description: "CASA DEL MARE INT. 2",
    comune: "BARI",
    province: "BA",
    address: "VIA DELLE PROVE 1",
    owner: "ESEMPIO ANNA",
  },
];

let accounts: Account[] = [
  { id: 1, label: "B&B Le Prove", username: "BA000001", kind: "single", defaultApartment: null },
  {
    id: 2,
    label: "Case del Mare",
    username: "BA000002",
    kind: "apartments",
    defaultApartment: 0,
  },
];

let settings: Settings = {
  receiptsDir: null,
  autoSync: true,
  syncHour: 9,
  notifyReceipts: true,
  notifyReminders: true,
  ntfyTopic: null,
  ntfyServer: "https://ntfy.sh",
  ocrEnabled: true,
  ollamaEnabled: false,
  ollamaUrl: "http://localhost:11434",
  ollamaModel: "qwen3.5:2b",
  purgeAfterReceipt: true,
  checkUpdates: true,
};

const guest = (fields: Partial<GuestInput>): GuestInput => ({
  guestType: "single",
  arrival: null,
  nights: 2,
  surname: "",
  name: "",
  sex: null,
  birthDate: null,
  birthComune: null,
  birthProvince: null,
  birthState: null,
  citizenship: null,
  document: null,
  ...fields,
});

const mario = guest({
  surname: "ROSSI",
  name: "MARIO",
  sex: "male",
  birthDate: "1980-05-01",
  birthComune: ROMA.code,
  birthProvince: "RM",
  birthState: ITALY,
  citizenship: ITALY,
  document: { docType: "IDELE", number: "CA00000AA", issuePlace: ROMA.code },
});

type StoredArrival = Omit<ArrivalDetail, "guestCount" | "firstGuest" | "settled">;

let nextId = 8;
let arrivals: StoredArrival[] = [
  { ...arrivalBase(7, day(-4), "draft"), guests: [{ ...mario, surname: "GIALLI" }] },
  { ...arrivalBase(6, day(-15), "draft"), anonymized: true },
  {
    ...arrivalBase(5, day(), "draft"),
    guests: [guest({ surname: "BIANCHI", name: "LUCIA", sex: "female", citizenship: ITALY })],
  },
  {
    ...arrivalBase(4, day(-1), "sent"),
    guests: [
      { ...mario, guestType: "familyHead" },
      { ...mario, guestType: "familyMember", name: "GIULIA", sex: "female", document: null },
    ],
    report: report(4, "send", "sent", [row(0), row(1)]),
  },
  {
    ...arrivalBase(3, day(-3), "partiallySent"),
    guests: [mario, { ...mario, surname: "VERDI" }],
    report: report(3, "send", "partiallySent", [row(0), row(1, "documento non valido")]),
  },
  {
    ...arrivalBase(2, day(-6), "uncertain"),
    guests: [{ ...mario, surname: "NERI" }],
    report: {
      ...report(2, "send", "uncertain", []),
      error: 'Il servizio non ha risposto in tempo. Controlla "Analisi Invii" sul portale, in giornata, prima di inviare di nuovo.',
    },
  },
  {
    ...arrivalBase(1, day(-12), "sent"),
    anonymized: true,
    report: report(1, "send", "sent", [row(0)]),
  },
];

function arrivalBase(
  id: number,
  arrivalDate: string,
  status: StoredArrival["status"],
): StoredArrival {
  const at = `${arrivalDate}T16:30:00Z`;
  return {
    id,
    accountId: 1,
    apartmentId: null,
    arrivalDate,
    status,
    createdAt: at,
    sentAt: status === "draft" || status === "failed" ? null : at,
    anonymized: false,
    guests: [],
    report: null,
  };
}

function row(index: number, detail: string | null = null): RowReport {
  if (!detail) return { index, ok: true, message: null, error: null };
  const error = { code: 12, description: "SCHEDINA_CAMPO_NON_CORRETTO", detail };
  return {
    index,
    ok: false,
    message: `${error.description}: ${detail} (codice ${error.code})`,
    error,
  };
}

function report(
  arrivalId: number,
  stage: SubmitReport["stage"],
  status: SubmitReport["status"],
  rows: RowReport[],
): SubmitReport {
  return {
    arrivalId,
    at: now(),
    stage,
    status,
    allAccepted: rows.length > 0 && rows.every((r) => r.ok),
    rows,
    error: null,
    resubmission: null,
  };
}

let receipts: Receipt[] = [2, 3, 5, 6, 9, 12, 16, 26].map((age) => ({
  accountId: 1,
  date: day(-age),
  state: age === 26 ? "error" : age === 5 || age === 9 ? "noSubmissions" : "downloaded",
  updatedAt: `${day(-age + 1)}T08:00:12Z`,
  available: ![5, 9, 26].includes(age),
}));

const syncStatuses = new Map<number, SyncStatus>([
  [
    1,
    {
      paused: false,
      lastAttempt: `${day()}T08:00:12Z`,
      lastSuccess: `${day()}T08:00:12Z`,
      lastError: null,
    },
  ],
]);

const log: LogEvent[] = [];
function record(level: LogEvent["level"], kind: string, accountId: number, message: string) {
  log.unshift({ id: log.length + 1, at: now(), accountId, level, kind, message });
}
record("info", "sync", 1, `Ricevuta del ${italian(day(-2))} scaricata.`);

let modelsPresent = false;
let downloading = false;
let autostart = false;
let notifications = false;

// --- eventi ----------------------------------------------------------------

const listeners = new Map<string, Set<(payload: unknown) => void>>();

export function mockListen(event: string, handler: (payload: unknown) => void): () => void {
  const handlers = listeners.get(event) ?? new Set();
  listeners.set(event, handlers.add(handler));
  if (event === "update-available") void automaticUpdateCheck();
  return () => handlers.delete(handler);
}

function emit(event: "ocr-models-progress", payload: OcrProgress): void;
function emit(event: "background-updated", payload: BackgroundReport): void;
function emit(event: "update-available", payload: UpdateInfo): void;
function emit(event: "update-progress", payload: UpdateProgress): void;
function emit(event: string, payload: unknown) {
  for (const handler of listeners.get(event) ?? []) handler(clone(payload));
}

// --- logica ----------------------------------------------------------------

function findArrival(id: number): StoredArrival {
  return arrivals.find((a) => a.id === id) ?? fail("notFound", `Arrivo ${id} non trovato`);
}

function summary({ guests, report: _, ...arrival }: StoredArrival): ArrivalSummary {
  const first = guests[0];
  return {
    ...arrival,
    guestCount: arrival.anonymized ? 1 : guests.length,
    firstGuest: (first && `${first.surname} ${first.name}`.trim()) || null,
    settled: settled(arrival.id),
  };
}

function settled(id: number): boolean {
  const { status, anonymized, report } = findArrival(id);
  if (status === "sent" || status === "uncertain") return status === "sent";
  if (anonymized) return true;
  const next = arrivals.find((a) => a.id === report?.resubmission);
  return status === "partiallySent" && !!next && next.status !== "draft" && next.status !== "failed";
}

const LABELS: Record<GuestField, string> = {
  guestType: "tipo alloggiato",
  arrival: "data di arrivo",
  nights: "giorni di permanenza",
  surname: "cognome",
  name: "nome",
  sex: "sesso",
  birthDate: "data di nascita",
  birthComune: "comune di nascita",
  birthProvince: "provincia di nascita",
  birthState: "stato di nascita",
  citizenship: "cittadinanza",
  documentType: "tipo documento",
  documentNumber: "numero documento",
  documentIssuePlace: "luogo di rilascio del documento",
};

/** Versione ridotta dei controlli veri. */
function check(arrivalDate: string, guests: GuestInput[]): GuestIssue[] {
  if (!guests.length) return [{ index: null, field: null, message: "nessun ospite inserito" }];
  return guests.flatMap((g, index) => {
    const issues: GuestIssue[] = [];
    const missing = (field: GuestField, value: unknown) => {
      if (value === null || value === undefined || value === "")
        issues.push({ index, field, message: `${LABELS[field]}: campo obbligatorio` });
    };
    missing("guestType", g.guestType);
    missing("nights", g.nights);
    missing("surname", g.surname.trim());
    missing("name", g.name.trim());
    missing("sex", g.sex);
    missing("birthDate", g.birthDate);
    missing("birthState", g.birthState);
    if (g.birthState === ITALY) missing("birthComune", g.birthComune);
    missing("citizenship", g.citizenship);
    if (g.guestType && !g.guestType.endsWith("Member")) {
      missing("documentType", g.document?.docType);
      missing("documentNumber", g.document?.number.trim());
      missing("documentIssuePlace", g.document?.issuePlace);
    }
    if (arrivalDate !== day() && arrivalDate !== day(-1))
      issues.push({
        index,
        field: "arrival",
        message: "la data di arrivo deve essere oggi o ieri",
      });
    if (g.nights !== null && (g.nights < 1 || g.nights > 30))
      issues.push({
        index,
        field: "nights",
        message: "i giorni di permanenza devono essere tra 1 e 30",
      });
    return issues;
  });
}

async function submit(id: number, mode: SubmitMode): Promise<SubmitReport> {
  const arrival = findArrival(id);
  if (arrival.status !== "draft" && arrival.status !== "failed")
    fail("notSendable", "Arrivo già inviato");
  const issues = check(arrival.arrivalDate, arrival.guests);
  if (issues.length)
    fail("validation", `Controlla i dati degli ospiti: ${issues.length} da correggere`, issues);
  await wait(900);
  const scenario = arrival.guests[0]?.surname.trim().toUpperCase();
  if (scenario === "RETE") fail("network", "Servizio Alloggiati non raggiungibile");
  const rows = arrival.guests.map((_, index) => row(index));
  const last = rows.length - 1;
  let result: SubmitReport;
  if (scenario === "SCARTATO") {
    rows[0] = row(0, "cognome non valido");
    result = report(id, "test", mode === "testOnly" ? arrival.status : "failed", rows);
  } else if (mode === "testOnly") {
    result = report(id, "test", arrival.status, rows);
  } else {
    await wait(900);
    if (scenario === "INCERTO") {
      result = report(id, "send", "uncertain", []);
      result.error =
        'Il servizio non ha risposto in tempo. Controlla "Analisi Invii" sul portale, in giornata, prima di inviare di nuovo.';
    } else {
      if (scenario === "PARZIALE") rows[last] = row(last, "documento non valido");
      result = report(id, "send", rows.every((r) => r.ok) ? "sent" : "partiallySent", rows);
    }
    arrival.sentAt = result.at;
  }
  arrival.status = result.status;
  arrival.report = result;
  record("info", "submit", arrival.accountId, `${result.stage === "send" ? "Invio" : "Verifica"}: ${rows.length} schedine`);
  return result;
}

async function sync(accountId: number): Promise<AccountSync> {
  await wait(700);
  const date = day(-1);
  const fresh = !receipts.some((r) => r.accountId === accountId && r.date === date);
  if (fresh)
    receipts.unshift({ accountId, date, state: "downloaded", updatedAt: now(), available: true });
  const at = now();
  syncStatuses.set(accountId, { paused: false, lastAttempt: at, lastSuccess: at, lastError: null });
  if (fresh) record("info", "sync", accountId, `Ricevuta del ${italian(date)} scaricata.`);
  return {
    accountId,
    report: {
      accountId,
      from: day(-30),
      to: date,
      days: fresh ? [{ date, outcome: "downloaded", message: null }] : [],
      downloaded: fresh ? 1 : 0,
      failed: 0,
      purged: 0,
      complete: true,
    },
    error: null,
  };
}

function reminders(): Reminder[] {
  const fromArrivals = arrivals.flatMap((a): Reminder[] => {
    const base = {
      key: `arrival:${a.id}`,
      accountId: a.accountId,
      arrivalId: a.id,
      date: a.arrivalDate,
    };
    const date = italian(a.arrivalDate);
    if (a.status === "uncertain")
      return [
        {
          ...base,
          kind: "uncertainSubmission",
          message: `L'invio dell'arrivo del ${date} ha esito incerto: controlla sul portale.`,
        },
      ];
    if ((a.status === "draft" || a.status === "failed") && a.arrivalDate >= day(-1))
      return [
        {
          ...base,
          kind: "draftNotSent",
          message:
            a.arrivalDate === day()
              ? `L'arrivo di oggi (${date}) non è ancora stato inviato.`
              : `L'arrivo di ieri (${date}) non è stato inviato: è l'ultimo giorno utile.`,
        },
      ];
    return [];
  });
  const expiring = receipts
    .filter((r) => r.state === "error")
    .map(
      (r): Reminder => ({
        key: `receipt:${r.accountId}:${r.date}`,
        kind: "receiptExpiring",
        accountId: r.accountId,
        arrivalId: null,
        date: r.date,
        message: `La ricevuta del ${italian(r.date)} si può scaricare ancora per 4 giorni.`,
      }),
    );
  return [...fromArrivals, ...expiring];
}

/** Le letture dispari sono il fronte, le pari il retro: per provare i due lati. */
let scans = 0;

function scanned(): GuestDraft {
  scans++;
  const field = <T>(
    value: T | null,
    confidence: ScanField<T>["confidence"] = "verified",
    source: ScanField<T>["source"] = "mrz",
  ): ScanField<T> => ({ value, confidence, source });
  if (scans % 2 === 0)
    return {
      surname: field<string>(null),
      name: field<string>(null),
      sex: field<"male">(null),
      birthDate: field<string>(null),
      birthComune: field<Place>(null),
      birthState: field<Place>(null),
      citizenship: field<Place>(null),
      documentType: field<DocType>(null),
      documentNumber: field("CA00000AA"),
      documentIssuePlace: field(ROMA),
      documentExpiry: field<string>(null),
      fieldsToCheck: ["surname", "name"],
      warnings: [],
    };
  return {
    surname: field("ROSSI", "likely"),
    name: field("MARIO", "likely"),
    sex: field("male"),
    birthDate: field("1980-05-01"),
    birthComune: field(ROMA, "verified", "fiscalCode"),
    birthState: field(ITALIA, "verified", "fiscalCode"),
    citizenship: field(ITALIA),
    documentType: field(DOC_TYPES[0] ?? null),
    documentNumber: field("CA00000AA"),
    documentIssuePlace: field<Place>(null, "guess", "ocr"),
    documentExpiry: field("2031-05-01"),
    fieldsToCheck: ["surname", "name", "documentIssuePlace"],
    warnings: ["Il comune di rilascio non è leggibile: inseriscilo a mano"],
  };
}

async function downloadModels() {
  if (downloading) fail("busy", "I modelli sono già in fase di scaricamento");
  downloading = true;
  const files = [
    ["text-detection.onnx", 2_500_000],
    ["text-recognition.onnx", 9_700_000],
  ] as const;
  for (const [index, [file, total]] of files.entries()) {
    for (let step = 0; step <= 10; step++) {
      emit("ocr-models-progress", {
        file,
        index,
        count: files.length,
        downloaded: (total * step) / 10,
        total,
      });
      await wait(120);
    }
  }
  downloading = false;
  modelsPresent = true;
  return null;
}

const UPDATE_KEY = "mock-update";
const VERSION = "0.1.0-mock";

async function checkUpdate(): Promise<UpdateInfo | null> {
  await wait(900);
  const scenario = localStorage.getItem(UPDATE_KEY);
  if (scenario === "offline")
    fail(
      "network",
      "Impossibile raggiungere la pagina delle versioni: controlla la connessione e riprova",
    );
  if (scenario !== "available" && scenario !== "manual" && scenario !== "broken") return null;
  return {
    version: "0.2.0",
    currentVersion: VERSION,
    // Con dei tag, che devono restare testo.
    notes: "Lettura dei documenti più precisa.\n<b>Corretto</b> l'orario dei promemoria.",
    date: `${day(-1)}T09:00:00Z`,
    canInstall: scenario !== "manual",
  };
}

async function automaticUpdateCheck() {
  if (!settings.checkUpdates) return;
  const info = await checkUpdate().catch(() => null);
  if (info) emit("update-available", info);
}

async function installUpdate() {
  const total = 14_200_000;
  for (let step = 0; step <= 20; step++) {
    emit("update-progress", { downloaded: (total * step) / 20, total });
    await wait(150);
  }
  await wait(900);
  if (localStorage.getItem(UPDATE_KEY) === "broken")
    fail("update", "La firma dell'aggiornamento non è valida: non è stato installato nulla");
  // Come il riavvio vero, sulla versione nuova.
  localStorage.removeItem(UPDATE_KEY);
  location.reload();
  return null;
}

function search(query: string, kind?: PlaceKind, limit = 20): Place[] {
  const text = query.trim().toUpperCase();
  if (!text) return [];
  return PLACES.filter((p) => (!kind || p.kind === kind) && p.name.includes(text))
    .sort((a, b) => a.name.indexOf(text) - b.name.indexOf(text) || a.name.length - b.name.length)
    .slice(0, limit);
}

function save(account: Account, credentials: CredentialsInput | null): Account {
  const username = account.username.trim();
  if (!username) fail("invalid", "Inserisci il nome utente");
  if (account.id === 0 && !credentials) fail("invalid", "Inserisci la password e la WSKEY");
  if (credentials && (!credentials.password || !credentials.wskey.trim()))
    fail("invalid", "Inserisci sia la password sia la WSKEY");
  if (accounts.some((a) => a.id !== account.id && a.username.toLowerCase() === username.toLowerCase()))
    fail("invalid", `Esiste già un account con l'utente ${username}`);
  const saved: Account = {
    ...account,
    id: account.id || nextId++,
    username,
    label: account.label.trim() || username,
    defaultApartment: account.kind === "single" ? null : account.defaultApartment,
  };
  accounts = [...accounts.filter((a) => a.id !== saved.id), saved];
  return saved;
}

function saveDraft(draft: ArrivalDraft): number {
  const guests = draft.guests.map((g) => ({ ...g, arrival: draft.arrivalDate }));
  const existing = draft.id === null ? null : findArrival(draft.id);
  if (existing && existing.status !== "draft" && existing.status !== "failed")
    fail("notSendable", "Arrivo già inviato");
  const id = existing?.id ?? nextId++;
  const saved: StoredArrival = {
    ...arrivalBase(id, draft.arrivalDate, "draft"),
    accountId: draft.accountId,
    apartmentId: draft.apartmentId,
    createdAt: existing?.createdAt ?? now(),
    guests,
  };
  arrivals = [saved, ...arrivals.filter((a) => a.id !== id)];
  return id;
}

function list(filter: ArrivalFilter, open: boolean): ArrivalSummary[] {
  return arrivals
    .filter(
      (a) =>
        (filter.accountId == null || a.accountId === filter.accountId) &&
        (!filter.statuses?.length || filter.statuses.includes(a.status)) &&
        (!filter.arrivalFrom || a.arrivalDate >= filter.arrivalFrom) &&
        (!filter.arrivalTo || a.arrivalDate <= filter.arrivalTo) &&
        (!open || !settled(a.id)) &&
        (!filter.sentOn || a.sentAt?.slice(0, 10) === filter.sentOn),
    )
    .sort((a, b) => b.arrivalDate.localeCompare(a.arrivalDate) || b.id - a.id)
    .slice(0, filter.limit ?? undefined)
    .map(summary);
}

/** PDF di una pagina con un testo, senza carattere incorporato. */
const PDF =
  "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>endobj\n4 0 obj<</Length 62>>stream\nBT /F1 28 Tf 60 740 Td (Ricevuta di prova: 2 schedine) Tj ET\nendstream endobj\n5 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF";

const CLOUD_MODEL =
  "I modelli cloud di Ollama inviano le foto a un servizio esterno: scegli un modello locale";

// Argomenti già controllati dai tipi di `api.ts`.
type Args = Record<string, any>;

const commands: Record<string, (args: Args) => unknown> = {
  list_accounts: () => accounts,
  save_account: ({ account, credentials }) => save(account, credentials),
  delete_account: ({ accountId }) => {
    const before = accounts.length;
    accounts = accounts.filter((a) => a.id !== accountId);
    arrivals = arrivals.filter((a) => a.accountId !== accountId);
    receipts = receipts.filter((r) => r.accountId !== accountId);
    return accounts.length < before;
  },
  login_check: async ({ accountId }) => {
    await wait(800);
    const account = accounts.find((a) => a.id === accountId);
    if (!account) return fail("notFound", `Account ${accountId} non trovato`);
    return { username: account.username, expires: new Date(Date.now() + 3_600_000).toISOString() };
  },
  list_apartments: ({ accountId }) => (accountId === 2 ? APARTMENTS : []),
  refresh_apartments: async () => {
    await wait(700);
    return APARTMENTS;
  },
  get_settings: () => settings,
  save_settings: ({ settings: changed }) => {
    if (/[:-]cloud$/i.test(changed.ollamaModel.trim())) fail("invalid", CLOUD_MODEL);
    return (settings = { ...clone(changed as Settings), receiptsDir: settings.receiptsDir });
  },
  pick_receipts_dir: () =>
    (settings = { ...settings, receiptsDir: "C:\\Users\\prova\\Documents\\Ricevute" }),
  reset_receipts_dir: () => (settings = { ...settings, receiptsDir: null }),
  get_autostart: () => autostart,
  set_autostart: ({ enabled }) => {
    autostart = enabled;
    return null;
  },
  search_places: ({ query, kind, limit }) => search(query, kind, limit),
  get_place: ({ code }) => PLACES.find((p) => p.code === code) ?? null,
  document_types: () => DOC_TYPES,
  save_draft: ({ draft }) => saveDraft(draft),
  get_arrival: ({ arrivalId }) => {
    const arrival = findArrival(arrivalId);
    return { ...summary(arrival), guests: arrival.guests, report: arrival.report };
  },
  list_arrivals: ({ filter, open }) => list(filter ?? {}, open ?? false),
  delete_arrival: ({ arrivalId }) => {
    const arrival = arrivals.find((a) => a.id === arrivalId);
    if (!arrival) return false;
    if (arrival.status !== "draft" && arrival.status !== "failed")
      fail("notSendable", "Arrivo già inviato");
    arrivals = arrivals.filter((a) => a !== arrival);
    return true;
  },
  check_guests: ({ arrivalDate, guests }) => check(arrivalDate, guests),
  submit_arrival: ({ arrivalId, mode }) => submit(arrivalId, mode),
  resolve_uncertain: ({ arrivalId, sent }) => {
    const arrival = findArrival(arrivalId);
    if (arrival.status !== "uncertain") fail("invalid", "L'esito di questo arrivo è già noto");
    arrival.status = sent ? "sent" : "draft";
    return null;
  },
  draft_from_rejected: ({ arrivalId }) => {
    const arrival = findArrival(arrivalId);
    const outcome = arrival.report;
    if (arrival.status !== "partiallySent" || !outcome)
      return fail("invalid", "Solo un arrivo inviato in parte ha schedine da reinviare");
    const existing = arrivals.find((a) => a.id === outcome.resubmission);
    if (existing) return existing.id;
    outcome.resubmission = saveDraft({
      id: null,
      accountId: arrival.accountId,
      apartmentId: arrival.apartmentId,
      arrivalDate: arrival.arrivalDate,
      guests: arrival.guests.filter((_, index) => !outcome.rows[index]?.ok),
    });
    return outcome.resubmission;
  },
  list_receipts: ({ accountId }) =>
    receipts
      .filter((r) => r.accountId === accountId)
      .sort((a, b) => b.date.localeCompare(a.date)),
  sync_now: async ({ accountId }) => {
    const syncs: AccountSync[] = [];
    for (const account of accounts)
      if (accountId === null || account.id === accountId) syncs.push(await sync(account.id));
    emit("background-updated", { syncs, reminders: [], purged: 0 });
    return syncs;
  },
  sync_status: ({ accountId }) =>
    syncStatuses.get(accountId) ?? {
      paused: false,
      lastAttempt: null,
      lastSuccess: null,
      lastError: null,
    },
  open_receipt: () => null,
  read_receipt: () => new TextEncoder().encode(PDF).buffer,
  open_receipts_dir: () => null,
  scan_document: async () => {
    if (!settings.ocrEnabled && !settings.ollamaEnabled)
      fail("ocrDisabled", "La lettura dei documenti è disattivata nelle impostazioni");
    if (settings.ocrEnabled && !modelsPresent)
      fail("modelsMissing", "Modelli OCR mancanti: scaricali dalle impostazioni");
    await wait(1500);
    return scanned();
  },
  discard_captures: () => null,
  ocr_status: () => ({
    modelsPresent,
    downloading,
    modelsDir: "C:\\Users\\prova\\AppData\\Roaming\\it.inalto.alloggiati\\modelli-ocr",
    attribution: "Modelli OCR: ocrs-models di Robert Knight, licenza CC BY-SA 4.0",
  }),
  download_ocr_models: downloadModels,
  delete_ocr_models: () => {
    modelsPresent = false;
    return null;
  },
  ollama_available: async () => {
    await wait(500);
    return false;
  },
  app_info: (): AppInfo => ({
    version: VERSION,
    platform: "windows",
    mobile: window.matchMedia("(max-width: 640px)").matches,
    today: day(),
    dataDir: "C:\\Users\\prova\\AppData\\Roaming\\it.inalto.alloggiati",
    receiptsDir:
      settings.receiptsDir ?? "C:\\Users\\prova\\AppData\\Roaming\\it.inalto.alloggiati\\ricevute",
    startupError: null,
  }),
  // Solo il comando: dal finto backend il portale non si apre mai.
  open_portal: () => null,
  list_reminders: reminders,
  list_events: ({ limit }) => log.slice(0, limit ?? 100),
  run_due_tasks: (): BackgroundReport => ({ syncs: [], reminders: [], purged: 0 }),
  notifications_permitted: () => notifications,
  request_notifications: () => (notifications = true),
  update_check: checkUpdate,
  update_install: installUpdate,
  open_downloads: () => null,
};

export async function mockInvoke(command: string, args: unknown = {}): Promise<unknown> {
  await wait(60);
  const run = commands[command];
  if (!run) throw new Error(`comando finto mancante: ${command}`);
  // Copie, come fa il passaggio reale per JSON.
  return clone(await run(clone(args) as Args));
}
