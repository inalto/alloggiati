/** Ospite in compilazione e passaggio da e verso la schedina. Solo funzioni pure. */
import { ITALY } from "./types.ts";
import type {
  GuestDraft,
  GuestField,
  GuestInput,
  GuestIssue,
  GuestType,
  IsoDate,
  PlaceCode,
  Sex,
} from "./types.ts";
import { capitalize } from "./format.ts";

export type ArrivalKind = "single" | "family" | "group";

export interface EditGuest {
  /** Stabile finché l'ospite esiste, per `{#each}`. */
  key: number;
  surname: string;
  name: string;
  sex: Sex | null;
  birthDate: IsoDate | null;
  born: "italy" | "abroad" | null;
  birthComune: PlaceCode | null;
  /** Solo per i nati all'estero. */
  birthState: PlaceCode | null;
  citizenship: PlaceCode | null;
  docType: string;
  docNumber: string;
  issuePlace: PlaceCode | null;
  /** Letti dal documento ma non sicuri, finché qualcuno non li guarda. */
  toCheck: GuestField[];
  /** Scritti a mano: una nuova lettura che non li trova non li cancella. */
  typed: GuestField[];
  warnings: string[];
  documentExpiry: IsoDate | null;
}

let nextKey = 1;

export const emptyGuest = (): EditGuest => ({
  key: nextKey++,
  surname: "",
  name: "",
  sex: null,
  birthDate: null,
  born: null,
  birthComune: null,
  birthState: null,
  citizenship: null,
  docType: "",
  docNumber: "",
  issuePlace: null,
  toCheck: [],
  typed: [],
  warnings: [],
  documentExpiry: null,
});

export const isBlank = (g: EditGuest) =>
  !g.surname.trim() &&
  !g.name.trim() &&
  !g.docNumber.trim() &&
  !g.docType &&
  g.sex === null &&
  g.birthDate === null &&
  g.born === null &&
  g.citizenship === null &&
  g.issuePlace === null;

export const guestName = (g: EditGuest) => `${g.surname} ${g.name}`.trim();

const TYPES: Record<ArrivalKind, { head: GuestType; member: GuestType }> = {
  single: { head: "single", member: "single" },
  family: { head: "familyHead", member: "familyMember" },
  group: { head: "groupHead", member: "groupMember" },
};

export const guestType = (kind: ArrivalKind, index: number): GuestType =>
  index === 0 ? TYPES[kind].head : TYPES[kind].member;

export const needsDocument = (type: GuestType) => !type.endsWith("Member");

const TYPE_LABELS: Record<GuestType, string> = {
  single: "Ospite singolo",
  familyHead: "Capofamiglia",
  groupHead: "Capogruppo",
  familyMember: "Familiare",
  groupMember: "Membro del gruppo",
};
export const typeLabel = (type: GuestType) => TYPE_LABELS[type];

export function toInput(g: EditGuest, type: GuestType, nights: number, arrival: IsoDate): GuestInput {
  return {
    guestType: type,
    arrival,
    nights,
    surname: g.surname.trim(),
    name: g.name.trim(),
    sex: g.sex,
    birthDate: g.birthDate,
    birthComune: g.born === "italy" ? g.birthComune : null,
    // La ricava il backend dal comune.
    birthProvince: null,
    birthState: g.born === "italy" ? ITALY : g.born === "abroad" ? g.birthState : null,
    citizenship: g.citizenship,
    document: needsDocument(type)
      ? { docType: g.docType, number: g.docNumber.trim(), issuePlace: g.issuePlace }
      : null,
  };
}

export function fromInput(input: GuestInput): EditGuest {
  const italian = input.birthState === ITALY || (!input.birthState && !!input.birthComune);
  const guest: EditGuest = {
    ...emptyGuest(),
    surname: input.surname,
    name: input.name,
    sex: input.sex,
    birthDate: input.birthDate,
    born: italian ? "italy" : input.birthState ? "abroad" : null,
    birthComune: input.birthComune,
    birthState: italian ? null : input.birthState,
    citizenship: input.citizenship,
    docType: input.document?.docType ?? "",
    docNumber: input.document?.number ?? "",
    issuePlace: input.document?.issuePlace ?? null,
  };
  // Non si sa più se vengono da una foto: una nuova lettura li conserva, segnalati.
  const filled: [GuestField, unknown][] = [
    ["surname", guest.surname],
    ["name", guest.name],
    ["sex", guest.sex],
    ["birthDate", guest.birthDate],
    ["birthState", guest.born],
    ["birthComune", guest.birthComune],
    ["citizenship", guest.citizenship],
    ["documentType", guest.docType],
    ["documentNumber", guest.docNumber],
    ["documentIssuePlace", guest.issuePlace],
  ];
  guest.typed = filled.filter(([, value]) => value).map(([field]) => field);
  return guest;
}

/**
 * Tipo di arrivo di una bozza salvata. `changed` se qualche ospite cambia ruolo:
 * succede con le schedine scartate, quando il loro capo è già stato registrato.
 */
export function arrivalKind(guests: GuestInput[]): { kind: ArrivalKind; changed: boolean } {
  const first = guests[0]?.guestType ?? "single";
  const alone = guests.length === 1;
  const kind: ArrivalKind =
    first === "single" || (alone && !needsDocument(first))
      ? "single"
      : first.startsWith("family")
        ? "family"
        : "group";
  const changed = guests.some((g, i) => g.guestType !== null && g.guestType !== guestType(kind, i));
  return { kind, changed };
}

const birthStateOf = (scan: GuestDraft): PlaceCode | null =>
  scan.birthState.value?.code ?? (scan.birthComune.value ? ITALY : null);

/** La foto è stata elaborata, ma non se ne è ricavato nulla. */
export const nothingRead = (scan: GuestDraft): boolean =>
  [
    scan.surname,
    scan.name,
    scan.sex,
    scan.birthDate,
    scan.birthComune,
    scan.birthState,
    scan.citizenship,
    scan.documentType,
    scan.documentNumber,
    scan.documentIssuePlace,
  ].every((field) => field.value === null);

/**
 * Riporta una lettura sull'ospite. Ciò che la foto non dice viene svuotato, perché
 * potrebbe venire dalla foto di un'altra persona; restano solo i campi scritti a
 * mano, da ricontrollare.
 */
export function applyScan(g: EditGuest, scan: GuestDraft): void {
  const check = new Set(scan.fieldsToCheck);
  const typed = new Set(g.typed);
  const take = <T>(field: GuestField, value: T | null, current: T, empty: T): T => {
    if (value !== null) {
      typed.delete(field);
      return value;
    }
    if (!typed.has(field)) return empty;
    check.add(field);
    return current;
  };
  g.surname = take("surname", scan.surname.value, g.surname, "");
  g.name = take("name", scan.name.value, g.name, "");
  g.sex = take("sex", scan.sex.value, g.sex, null);
  g.birthDate = take("birthDate", scan.birthDate.value, g.birthDate, null);
  g.citizenship = take("citizenship", scan.citizenship.value?.code ?? null, g.citizenship, null);
  g.docType = take("documentType", scan.documentType.value?.code ?? null, g.docType, "");
  g.docNumber = take("documentNumber", scan.documentNumber.value, g.docNumber, "");
  g.issuePlace = take(
    "documentIssuePlace",
    scan.documentIssuePlace.value?.code ?? null,
    g.issuePlace,
    null,
  );

  const state = birthStateOf(scan);
  const born = state === null ? null : state === ITALY ? "italy" : "abroad";
  const previous = g.born;
  g.born = take("birthState", born, g.born, null);
  if (born !== null) g.birthState = born === "abroad" ? state : null;
  else if (g.born === null) g.birthState = null;
  // Il comune scritto a mano vale solo se resta un nato in Italia.
  if (g.born !== previous) typed.delete("birthComune");
  g.birthComune =
    g.born === "italy"
      ? take("birthComune", scan.birthComune.value?.code ?? null, g.birthComune, null)
      : null;
  if (g.born !== "italy") check.delete("birthComune");

  g.toCheck = [...check];
  g.typed = [...typed];
  g.warnings = scan.warnings;
  g.documentExpiry = scan.documentExpiry.value;
}

/**
 * Aggiunge la lettura dell'altro lato dello stesso documento: riempie i campi vuoti,
 * sostituisce quelli incerti con valori sicuri e non cancella nulla. Se i due lati si
 * contraddicono resta il valore di prima, da controllare.
 */
export function mergeScan(g: EditGuest, scan: GuestDraft): void {
  const unsure = new Set(scan.fieldsToCheck);
  const check = new Set(g.toCheck);
  const typed = new Set(g.typed);
  const conflicts: GuestField[] = [];
  /** Vero se va preso il valore nuovo. */
  const wins = (field: GuestField, value: string | null, current: string | null): boolean => {
    if (value === null) return false;
    const known = current?.trim().toUpperCase();
    if (known && known !== value.toUpperCase() && !(check.has(field) && !unsure.has(field))) {
      check.add(field);
      conflicts.push(field);
      return false;
    }
    if (!unsure.has(field)) check.delete(field);
    else if (!known) check.add(field);
    if (known === value.toUpperCase()) return false;
    typed.delete(field);
    return true;
  };

  if (wins("surname", scan.surname.value, g.surname)) g.surname = scan.surname.value ?? "";
  if (wins("name", scan.name.value, g.name)) g.name = scan.name.value ?? "";
  if (wins("sex", scan.sex.value, g.sex)) g.sex = scan.sex.value;
  if (wins("birthDate", scan.birthDate.value, g.birthDate)) g.birthDate = scan.birthDate.value;
  const citizenship = scan.citizenship.value?.code ?? null;
  if (wins("citizenship", citizenship, g.citizenship)) g.citizenship = citizenship;
  const docType = scan.documentType.value?.code ?? null;
  if (wins("documentType", docType, g.docType)) g.docType = docType ?? "";
  if (wins("documentNumber", scan.documentNumber.value, g.docNumber))
    g.docNumber = scan.documentNumber.value ?? "";
  const issuePlace = scan.documentIssuePlace.value?.code ?? null;
  if (wins("documentIssuePlace", issuePlace, g.issuePlace)) g.issuePlace = issuePlace;

  const state = birthStateOf(scan);
  const current = g.born === "italy" ? ITALY : g.born === "abroad" ? g.birthState : null;
  if (wins("birthState", state, current)) {
    g.born = state === ITALY ? "italy" : "abroad";
    g.birthState = state === ITALY ? null : state;
    if (state !== ITALY) {
      g.birthComune = null;
      check.delete("birthComune");
      typed.delete("birthComune");
    }
  }
  const comune = scan.birthComune.value?.code ?? null;
  if (g.born === "italy" && state === ITALY && wins("birthComune", comune, g.birthComune))
    g.birthComune = comune;

  g.toCheck = [...check];
  g.typed = [...typed];
  g.warnings = [...scan.warnings];
  if (conflicts.length) {
    const fields = conflicts.map((field) => FIELD_LABELS[field].toLowerCase()).join(", ");
    g.warnings.unshift(`Le due foto non coincidono (${fields}): sono dello stesso documento?`);
  }
  g.documentExpiry = scan.documentExpiry.value ?? g.documentExpiry;
}

const DOCUMENT_FIELDS: GuestField[] = ["documentType", "documentNumber", "documentIssuePlace"];

/** Campi ancora da guardare che finiscono davvero nella schedina. */
export const pendingChecks = (g: EditGuest, type: GuestType) =>
  needsDocument(type) ? g.toCheck : g.toCheck.filter((f) => !DOCUMENT_FIELDS.includes(f));

export const FIELD_LABELS: Record<GuestField, string> = {
  guestType: "Tipo di ospite",
  arrival: "Data di arrivo",
  nights: "Notti",
  surname: "Cognome",
  name: "Nome",
  sex: "Sesso",
  birthDate: "Data di nascita",
  birthComune: "Comune di nascita",
  birthProvince: "Comune di nascita",
  birthState: "Luogo di nascita",
  citizenship: "Cittadinanza",
  documentType: "Tipo di documento",
  documentNumber: "Numero del documento",
  documentIssuePlace: "Luogo di rilascio",
};

/** Testo da mettere accanto al campo: senza il numero dell'ospite e il nome del campo. */
export function issueText(issue: GuestIssue): string {
  const text = issue.message.replace(/^ospite \d+: /, "");
  if (text.endsWith("campo obbligatorio")) return "Campo obbligatorio";
  return capitalize(text.replace(/^[a-z' ]{4,40}: /, ""));
}
