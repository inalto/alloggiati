/**
 * Campi letti dalla foto e non ancora controllati. La bozza nell'archivio non li
 * prevede, e senza di loro, riaprendola, un dato incerto sembrerebbe sicuro.
 * Contiene solo numeri di arrivo e nomi di campi, mai i valori.
 */
import type { GuestField } from "../lib/api";

const KEY = "daControllare";
/** Le bozze oltre la data di arrivo non si inviano più: bastano le ultime. */
const MAX_ARRIVALS = 50;

type Stored = Record<string, GuestField[][]>;

function read(): Stored {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return typeof value === "object" && value !== null ? (value as Stored) : {};
  } catch {
    return {};
  }
}

function write(all: Stored) {
  try {
    const recent = Object.entries(all).slice(-MAX_ARRIVALS);
    localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(recent)));
  } catch {
    // Spazio non disponibile: i campi restano segnalati finché l'arrivo è aperto.
  }
}

export const readChecks = (arrivalId: number): GuestField[][] => read()[arrivalId] ?? [];

export function writeChecks(arrivalId: number, checks: GuestField[][]) {
  const all = read();
  if (checks.some((fields) => fields.length)) all[arrivalId] = checks;
  else if (arrivalId in all) delete all[arrivalId];
  else return;
  write(all);
}

export function clearChecks(arrivalId: number) {
  writeChecks(arrivalId, []);
}
