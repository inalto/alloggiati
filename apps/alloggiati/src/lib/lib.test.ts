// `npm test`: funzioni pure, con il test runner di Node.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { addDays, formatDay, maskDate, parseDate } from "./format.ts";
import {
  applyScan,
  arrivalKind,
  emptyGuest,
  fromInput,
  isBlank,
  issueText,
  mergeScan,
  nothingRead,
  toInput,
} from "./guests.ts";
import { remoteHost } from "./ollama.ts";
import { ITALY, type GuestDraft, type Place } from "./types.ts";
import { installStep, percent } from "./updates.ts";

const none = { value: null, confidence: "guess", source: "ocr" } as const;
const got = <T>(value: T) => ({ value, confidence: "verified", source: "mrz" }) as const;
const place = (code: string): Place => ({
  code,
  name: "X",
  province: "ES",
  endValidity: null,
  kind: "state",
});
const scan = (fields: Partial<GuestDraft>): GuestDraft => ({
  surname: none,
  name: none,
  sex: none,
  birthDate: none,
  birthComune: none,
  birthState: none,
  citizenship: none,
  documentType: none,
  documentNumber: none,
  documentIssuePlace: none,
  documentExpiry: none,
  fieldsToCheck: [],
  warnings: [],
  ...fields,
});

test("la data si impagina mentre si scrive", () => {
  assert.equal(maskDate("0"), "0");
  assert.equal(maskDate("01"), "01");
  assert.equal(maskDate("010"), "01/0");
  assert.equal(maskDate("01051980"), "01/05/1980");
  assert.equal(maskDate("1/5/1980"), "01/05/1980");
  assert.equal(maskDate("1."), "01");
  assert.equal(maskDate("01/5/"), "01/05");
  // Cancellando non ricompare la barra.
  assert.equal(maskDate("01/"), "01");
  assert.equal(maskDate("01/05/19801"), "01/05/1980");
});

test("solo date esistenti", () => {
  assert.equal(parseDate("29/02/2024"), "2024-02-29");
  assert.equal(parseDate("29/02/2023"), null);
  assert.equal(parseDate("31/04/1980"), null);
  assert.equal(parseDate("01/13/1980"), null);
  assert.equal(parseDate("01/05/80"), null);
});

test("giorni relativi anche a cavallo dell'anno", () => {
  assert.equal(addDays("2027-01-01", -1), "2026-12-31");
  assert.equal(formatDay("2026-12-31", "2027-01-01"), "ieri");
  assert.match(formatDay("2026-12-20", "2027-01-01"), /20 dicembre 2026$/);
});

test("andata e ritorno della schedina", () => {
  const g = { ...emptyGuest(), surname: " ROSSI ", born: "italy" as const, birthComune: "412058091" };
  const input = toInput(g, "single", 2, "2026-12-29");
  assert.equal(input.surname, "ROSSI");
  assert.equal(input.birthState, ITALY);
  assert.equal(fromInput(input).born, "italy");
  // Per un familiare il documento non parte, anche se è stato letto.
  assert.equal(toInput({ ...g, docNumber: "AA1" }, "familyMember", 2, "2026-12-29").document, null);
});

test("estero senza stato scelto non diventa Italia", () => {
  const input = toInput({ ...emptyGuest(), born: "abroad", birthComune: "412058091" }, "single", 1, "2026-12-29");
  assert.equal(input.birthState, null);
  assert.equal(input.birthComune, null);
});

test("una seconda foto non lascia i dati della prima", () => {
  const g = emptyGuest();
  applyScan(g, scan({ surname: got("ROSSI"), documentNumber: got("CA1") }));
  g.name = "MARIO";
  g.typed.push("name");
  applyScan(g, scan({ surname: got("VERDI") }));
  assert.equal(g.surname, "VERDI");
  assert.equal(g.docNumber, "");
  assert.equal(g.name, "MARIO");
  assert.deepEqual(g.toCheck, ["name"]);
});

test("l'altro lato completa senza cancellare", () => {
  const g = emptyGuest();
  applyScan(
    g,
    scan({
      surname: got("ROSSI"),
      name: got("MARLO"),
      documentNumber: got("CA1"),
      fieldsToCheck: ["name", "documentIssuePlace"],
    }),
  );
  mergeScan(
    g,
    scan({
      surname: got("ROSSI"),
      name: got("MARIO"),
      documentIssuePlace: got(place("412058091")),
      birthComune: got(place("412058091")),
      fieldsToCheck: ["documentNumber"],
    }),
  );
  assert.equal(g.docNumber, "CA1");
  assert.equal(g.name, "MARIO");
  assert.equal(g.issuePlace, "412058091");
  assert.equal(g.born, "italy");
  assert.equal(g.birthComune, "412058091");
  assert.deepEqual(g.toCheck, []);
  assert.deepEqual(g.warnings, []);
});

test("due lati in contrasto: resta il primo valore, da controllare", () => {
  const g = emptyGuest();
  applyScan(g, scan({ surname: got("ROSSI"), birthState: got(place(ITALY)) }));
  mergeScan(g, scan({ surname: got("VERDI"), birthState: got(place("100000215")) }));
  assert.equal(g.surname, "ROSSI");
  assert.equal(g.born, "italy");
  assert.deepEqual(g.toCheck.sort(), ["birthState", "surname"]);
  assert.match(g.warnings[0] ?? "", /cognome, luogo di nascita/);
  // Un dato scritto a mano con altre maiuscole è lo stesso dato.
  const typed = { ...emptyGuest(), surname: "Rossi" };
  mergeScan(typed, scan({ surname: got("ROSSI") }));
  assert.equal(typed.surname, "Rossi");
  assert.deepEqual(typed.toCheck, []);
});

test("foto da cui non si legge nulla", () => {
  assert.ok(nothingRead(scan({ fieldsToCheck: ["surname"] })));
  assert.ok(!nothingRead(scan({ sex: got("male") })));
});

test("nato all'estero: niente comune", () => {
  const g = { ...emptyGuest(), born: "italy" as const, birthComune: "412058091" };
  g.typed.push("birthComune", "birthState");
  applyScan(g, scan({ birthState: got(place("100000215")), fieldsToCheck: ["birthComune"] }));
  assert.equal(g.born, "abroad");
  assert.equal(g.birthState, "100000215");
  assert.equal(g.birthComune, null);
  assert.deepEqual(g.toCheck, []);
});

test("tipo di arrivo delle bozze", () => {
  const input = (type: Parameters<typeof toInput>[1]) => toInput(emptyGuest(), type, 1, "2026-12-29");
  assert.deepEqual(arrivalKind([input("familyHead")]), { kind: "family", changed: false });
  assert.deepEqual(arrivalKind([input("familyMember")]), { kind: "single", changed: true });
  assert.deepEqual(arrivalKind([input("groupMember"), input("groupMember")]), {
    kind: "group",
    changed: true,
  });
  assert.deepEqual(arrivalKind([input("single"), input("single")]), {
    kind: "single",
    changed: false,
  });
});

test("testi dei problemi", () => {
  const text = (message: string) => issueText({ index: 0, field: null, message });
  assert.equal(text("ospite 1: cognome: campo obbligatorio"), "Campo obbligatorio");
  assert.equal(text("ospite 2: cognome: massimo 50 caratteri"), "Massimo 50 caratteri");
  assert.equal(
    text("ospite 1: capo famiglia senza alcun componente"),
    "Capo famiglia senza alcun componente",
  );
});

test("ospite vuoto", () => {
  assert.ok(isBlank(emptyGuest()));
  assert.ok(!isBlank({ ...emptyGuest(), sex: "male" }));
});

test("solo questo computer è locale per Ollama", () => {
  assert.equal(remoteHost("http://localhost:11434"), null);
  assert.equal(remoteHost("http://127.0.0.1:11434"), null);
  assert.equal(remoteHost("http://[::1]:11434"), null);
  assert.equal(remoteHost("http://192.168.1.20:11434"), "192.168.1.20");
  assert.equal(remoteHost("https://127.0.0.1.example.com"), "127.0.0.1.example.com");
  assert.equal(remoteHost("http://localhost@example.com"), "example.com");
});

test("avanzamento dell'aggiornamento", () => {
  assert.equal(percent(null), null);
  assert.equal(percent({ downloaded: 10, total: null }), null);
  assert.equal(percent({ downloaded: 0, total: 200 }), 0);
  // 100 solo quando lo scaricamento è davvero finito.
  assert.equal(percent({ downloaded: 1999, total: 2000 }), 99);
  assert.equal(percent({ downloaded: 2000, total: 2000 }), 100);
  assert.match(installStep(null), /^Scaricamento/);
  assert.match(installStep({ downloaded: 5, total: 5 }), /^Installazione/);
});

test("stessi comandi in Rust, api.ts e mock.ts", () => {
  const names = (path: string, pattern: RegExp) => {
    const text = readFileSync(new URL(path, import.meta.url), "utf8");
    return [...new Set(Array.from(text.matchAll(pattern), (match) => match[1]))].sort();
  };
  const rust = names("../../src-tauri/src/commands/mod.rs", /^ {8}\w+::(\w+),/gm);
  assert.ok(rust.includes("update_check"));
  assert.deepEqual(names("./api.ts", /\bcall<.+>\(\s*"(\w+)"/g), rust);
  const mock = readFileSync(new URL("./mock.ts", import.meta.url), "utf8");
  const start = mock.indexOf("const commands:");
  const table = mock.slice(start, mock.indexOf("\n}", start));
  assert.deepEqual(Array.from(table.matchAll(/^ {2}(\w+):/gm), (match) => match[1]).sort(), rust);
});
