import { SvelteMap, SvelteSet } from "svelte/reactivity";
import {
  checkGuests,
  deleteArrival,
  getArrival,
  saveDraft,
  submitArrival,
  toUiError,
  type ArrivalDraft,
  type GuestField,
  type GuestIssue,
  type IsoDate,
  type SubmitMode,
  type SubmitReport,
  type UiError,
} from "../lib/api";
import { app } from "../lib/app.svelte";
import {
  arrivalKind,
  emptyGuest,
  fromInput,
  guestType,
  isBlank,
  pendingChecks,
  toInput,
  type ArrivalKind,
  type EditGuest,
} from "../lib/guests";
import { clearChecks, readChecks, writeChecks } from "./checks";

const SAVE_DELAY_MS = 700;
export const MAX_NIGHTS = 30;

/** Un arrivo in compilazione, dalla prima schermata all'esito. */
export class Checkin {
  id = $state<number | null>(null);
  accountId = $state(0);
  apartmentId = $state<number | null>(null);
  kind = $state<ArrivalKind>("single");
  date = $state<IsoDate>("");
  nights = $state(1);
  guests = $state<EditGuest[]>([emptyGuest()]);
  /** Vero se il ruolo di qualche ospite è cambiato riaprendo la bozza. */
  rolesChanged = $state(false);

  saveState = $state<"idle" | "saving" | "saved" | "error">("idle");
  saveError = $state.raw<UiError | null>(null);
  issues = $state.raw<GuestIssue[]>([]);
  report = $state.raw<SubmitReport | null>(null);
  busy = $state<SubmitMode | null>(null);
  /** Foto dei documenti per ospite, per il confronto. Solo in memoria, fino alla chiusura. */
  readonly photos = new SvelteMap<number, Blob[]>();
  /** Ospiti che si è già provato a completare: prima i campi vuoti non sono errori. */
  readonly tried = new SvelteSet<number>();

  #saved = "";
  #reported = "";
  #timer: ReturnType<typeof setTimeout> | undefined;
  #running: Promise<boolean> | null = null;
  /** Creata qui e mai compilata: si elimina uscendo. */
  #created = false;
  #closed = false;

  readonly draft = $derived.by<ArrivalDraft>(() => ({
    id: this.id,
    accountId: this.accountId,
    apartmentId: this.apartmentId,
    arrivalDate: this.date,
    guests: this.guests.map((g, i) => toInput(g, guestType(this.kind, i), this.nights, this.date)),
  }));
  /** Senza `id`, che cambia da solo al primo salvataggio. */
  readonly #content = $derived(JSON.stringify({ ...this.draft, id: null }));
  readonly #checks = $derived(this.guests.map((g) => [...g.toCheck]));

  /** Primo ospite con dati letti dalla foto e non ancora guardati, o -1. */
  readonly firstUnchecked = $derived(
    this.guests.findIndex((g, i) => pendingChecks(g, guestType(this.kind, i)).length > 0),
  );
  readonly blank = $derived(this.guests.every(isBlank));

  static create(): Checkin {
    const checkin = new Checkin();
    const account = app.account;
    checkin.accountId = account?.id ?? 0;
    checkin.apartmentId = account?.defaultApartment ?? null;
    checkin.date = app.today;
    checkin.#saved = checkin.#content;
    return checkin;
  }

  /** `null` se l'arrivo non si può più modificare. */
  static async load(id: number): Promise<Checkin | null> {
    const arrival = await getArrival(id);
    if ((arrival.status !== "draft" && arrival.status !== "failed") || arrival.anonymized) return null;
    const checkin = new Checkin();
    const { kind, changed } = arrivalKind(arrival.guests);
    const checks = readChecks(id);
    checkin.id = id;
    checkin.accountId = arrival.accountId;
    checkin.apartmentId = arrival.apartmentId;
    checkin.kind = kind;
    checkin.rolesChanged = changed;
    checkin.date = arrival.arrivalDate;
    checkin.nights = arrival.guests[0]?.nights ?? 1;
    if (arrival.guests.length) {
      checkin.guests = arrival.guests.map((g, i) => ({ ...fromInput(g), toCheck: checks[i] ?? [] }));
    }
    checkin.#saved = checkin.#content;
    // Dopo un rifiuto si riparte dai motivi, se nel frattempo nulla è cambiato.
    if (arrival.status === "failed" && !changed) {
      checkin.report = arrival.report;
      checkin.#reported = checkin.#content;
    }
    return checkin;
  }

  type = (index: number) => guestType(this.kind, index);
  checksOf = (index: number) => {
    const guest = this.guests[index];
    return guest ? pendingChecks(guest, this.type(index)) : [];
  };
  issuesOf = (index: number) => this.issues.filter((i) => i.index === index);

  /** Da un `$effect`: salva dopo una breve pausa e scarta gli esiti superati. */
  watch() {
    const content = this.#content;
    if (this.id !== null) writeChecks(this.id, this.#checks);
    if (this.report && content !== this.#reported) this.report = null;
    clearTimeout(this.#timer);
    // Finché non c'è un ospite o un id non vale la pena di creare una bozza.
    if (content === this.#saved || (this.id === null && this.blank)) return;
    this.#timer = setTimeout(() => void this.save(), SAVE_DELAY_MS);
  }

  /** L'utente ha cambiato un campo: non è più da controllare né sbagliato. */
  touch(index: number, field: GuestField) {
    const guest = this.guests[index];
    if (!guest) return;
    guest.toCheck = guest.toCheck.filter((f) => f !== field);
    if (!guest.typed.includes(field)) guest.typed.push(field);
    const twin: GuestField | null = field === "birthComune" ? "birthProvince" : null;
    this.issues = this.issues.filter(
      (i) => i.index !== index || (i.field !== field && i.field !== twin),
    );
  }

  setCount(count: number) {
    while (this.guests.length < count) this.guests.push(emptyGuest());
    for (const guest of this.guests.splice(count)) this.#forget(guest);
    this.issues = [];
  }

  removeGuest(index: number) {
    for (const guest of this.guests.splice(index, 1)) this.#forget(guest);
    this.issues = [];
  }

  /** Il primo ospite è sempre il capo, l'unico di cui si invia il documento. */
  makeHead(index: number) {
    this.guests.unshift(...this.guests.splice(index, 1));
    this.issues = [];
  }

  #forget(guest: EditGuest) {
    this.photos.delete(guest.key);
    this.tried.delete(guest.key);
  }

  /** Salva subito. Un salvataggio per volta, finché non resta nulla da salvare. */
  save(force = false): Promise<boolean> {
    clearTimeout(this.#timer);
    this.#running ??= this.#saveAll(force).finally(() => (this.#running = null));
    return this.#running;
  }

  async #saveAll(force: boolean): Promise<boolean> {
    while (!this.#closed && (force || this.#content !== this.#saved)) {
      force = false;
      const content = this.#content;
      this.saveState = "saving";
      try {
        const created = this.id === null;
        this.id = await saveDraft($state.snapshot(this.draft) as ArrivalDraft);
        if (created) this.#created = true;
        this.#saved = content;
        this.saveState = "saved";
        this.saveError = null;
      } catch (error) {
        this.saveState = "error";
        this.saveError = toUiError(error);
        return false;
      }
    }
    // Chiuso con modifiche non salvate: l'archivio non corrisponde a ciò che si vede.
    return this.#content === this.#saved;
  }

  /** Controllo locale. Vero se non manca nulla. */
  async check(): Promise<boolean> {
    this.issues = await checkGuests(
      this.date,
      $state.snapshot(this.draft.guests) as ArrivalDraft["guests"],
    );
    return this.issues.length === 0;
  }

  /**
   * Verifica o invia. Se fallisce non si sa sempre a che punto: chi chiama
   * rilegge lo stato dell'arrivo.
   */
  async submit(mode: SubmitMode): Promise<SubmitReport> {
    this.busy = mode;
    try {
      if (!(await this.save(this.id === null)) || this.id === null) {
        throw this.saveError ?? toUiError(null);
      }
      const content = this.#content;
      const report = await submitArrival(this.id, mode);
      this.issues = [];
      this.report = report;
      this.#reported = content;
      if (report.status !== "draft" && report.status !== "failed") clearChecks(this.id);
      return report;
    } catch (error) {
      const failure = toUiError(error);
      if (failure.kind === "validation") this.issues = failure.issues;
      throw failure;
    } finally {
      this.busy = null;
    }
  }

  /** Inviato, eliminato o abbandonato: da qui in poi non va più toccato. */
  seal() {
    this.#closed = true;
    this.photos.clear();
    clearTimeout(this.#timer);
  }

  async discard(): Promise<void> {
    clearTimeout(this.#timer);
    await this.#running;
    if (this.id !== null) {
      // Un salvataggio durante l'eliminazione fallirebbe; se non riesce si continua.
      this.#closed = true;
      try {
        await deleteArrival(this.id);
      } catch (error) {
        this.#closed = false;
        throw error;
      }
      clearChecks(this.id);
    }
    this.seal();
  }

  /** All'uscita: salva ciò che resta, o elimina la bozza rimasta vuota. */
  async close(): Promise<void> {
    if (this.#closed) return;
    try {
      if (this.blank && (this.id === null || this.#created)) await this.discard();
      else await this.save();
    } catch {
      // Resta al più una bozza vuota, visibile nell'elenco.
    }
    this.seal();
  }
}
