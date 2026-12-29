/** Date e testi in italiano. Le date `aaaa-mm-gg` non passano mai dal fuso del dispositivo. */
import type { IsoDate, IsoTimestamp, RowReport } from "./types.ts";

const ZONE = "Europe/Rome";
const utc = (date: IsoDate) => new Date(`${date}T12:00:00Z`);

export function addDays(date: IsoDate, days: number): IsoDate {
  const result = utc(date);
  result.setUTCDate(result.getUTCDate() + days);
  return result.toISOString().slice(0, 10);
}

/** `gg/mm/aaaa` */
export const formatDate = (date: IsoDate) => date.split("-").reverse().join("/");

const longDay = new Intl.DateTimeFormat("it-IT", {
  weekday: "short",
  day: "numeric",
  month: "long",
  timeZone: "UTC",
});

/** "oggi", "ieri", oppure "lun 5 gennaio" (con l'anno se diverso). */
export function formatDay(date: IsoDate, today: IsoDate): string {
  if (date === today) return "oggi";
  if (date === addDays(today, -1)) return "ieri";
  const text = longDay.format(utc(date));
  return date.slice(0, 4) === today.slice(0, 4) ? text : `${text} ${date.slice(0, 4)}`;
}

const month = new Intl.DateTimeFormat("it-IT", { month: "long", year: "numeric", timeZone: "UTC" });
export const formatMonth = (date: IsoDate) => capitalize(month.format(utc(date)));

const romeDate = new Intl.DateTimeFormat("en-CA", { timeZone: ZONE });
const romeTime = new Intl.DateTimeFormat("it-IT", {
  timeZone: ZONE,
  hour: "2-digit",
  minute: "2-digit",
});

/** Giorno italiano di un istante. */
export const dateInRome = (at: IsoTimestamp): IsoDate => romeDate.format(new Date(at));

/** "oggi alle 09:00" */
export const formatInstant = (at: IsoTimestamp, today: IsoDate) =>
  `${formatDay(dateInRome(at), today)} alle ${romeTime.format(new Date(at))}`;

export const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

export const plural = (count: number, one: string, many: string) =>
  `${count} ${count === 1 ? one : many}`;

/**
 * Impagina le cifre come `gg/mm/aaaa` mentre si scrive. Accetta anche `1/5/1980`:
 * una barra dopo una sola cifra aggiunge lo zero.
 */
export function maskDate(text: string): string {
  const padded = text
    .replace(/^\s*(\d)[^\d]+/, "0$1")
    .replace(/^(\D*\d\D*\d\D*)(\d)[^\d]+/, "$10$2");
  const digits = padded.replace(/\D/g, "").slice(0, 8);
  return [digits.slice(0, 2), digits.slice(2, 4), digits.slice(4)].filter(Boolean).join("/");
}

/** Da `gg/mm/aaaa`; `null` se incompleta o inesistente. */
export function parseDate(text: string): IsoDate | null {
  const match = /^(\d{2})\/(\d{2})\/(\d{4})$/.exec(text.trim());
  if (!match) return null;
  const iso = `${match[3]}-${match[2]}-${match[1]}`;
  const date = utc(iso);
  return !Number.isNaN(date.getTime()) && date.toISOString().slice(0, 10) === iso ? iso : null;
}

/** Motivo dello scarto senza il nome tecnico, che resta solo se è l'unica informazione. */
export function rowMessage(row: RowReport): string {
  const text = row.error?.detail.trim() || row.error?.description.trim() || row.message;
  return text ? capitalize(text) : "Scartata senza una spiegazione";
}
