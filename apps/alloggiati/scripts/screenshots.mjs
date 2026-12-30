// Rigenera docs/screenshots dall'interfaccia con i dati finti di src/lib/mock.ts.
// Uso, da apps/alloggiati: npm run screenshots
// Avvia da sé Vite in modalità mock; serve Microsoft Edge installato.

import { mkdir, readdir, rm } from "node:fs/promises";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { createServer } from "vite";

const root = join(import.meta.dirname, "..");
const out = join(root, "docs", "screenshots");

const MOBILE = { name: "mobile", viewport: { width: 390, height: 844 }, deviceScaleFactor: 2 };
const DESKTOP = { name: "desktop", viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1 };
/** Le schermate ripetute anche in tema scuro. */
const DARK = ["home", "campi-letti", "riepilogo", "ricevute", "informazioni"];

let url;
let browser;

async function open(device, scheme, init) {
  const context = await browser.newContext({
    viewport: device.viewport,
    deviceScaleFactor: device.deviceScaleFactor,
    colorScheme: scheme,
    locale: "it-IT",
    timezoneId: "Europe/Rome",
  });
  // Nulla deve uscire dal computer.
  await context.route(
    (target) => !["localhost", "127.0.0.1", "[::1]"].includes(target.hostname) && target.protocol.startsWith("http"),
    (route) => route.abort(),
  );
  const page = await context.newPage();
  // Pomeriggio di oggi: di notte le ricevute "scaricate alle 9" sarebbero nel futuro.
  const today = new Intl.DateTimeFormat("en-CA", { timeZone: "Europe/Rome" }).format(new Date());
  await page.clock.setFixedTime(new Date(`${today}T15:30:00Z`));
  page.setDefaultTimeout(15_000);
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  if (init) await page.addInitScript(init);
  await page.goto(url);
  await page.getByRole("button", { name: /Nuovo arrivo/ }).waitFor();
  return { context, page, errors };
}

/** Salva la schermata quando messaggi, caricamenti e animazioni sono finiti. */
async function save(page, file, { busy = false } = {}) {
  await page.mouse.move(0, 0);
  if (!busy) {
    await page.locator(".toast").first().waitFor({ state: "detached" });
    await page.getByText("Caricamento…").first().waitFor({ state: "detached" });
    await page.getByText("Salvataggio…").waitFor({ state: "detached" });
  }
  await page.evaluate(async () => {
    await document.fonts.ready;
    await Promise.all([...document.images].map((image) => image.decode().catch(() => undefined)));
  });
  await page.waitForTimeout(250);
  await page.screenshot({ path: join(out, file) });
  console.log(file);
}

const blur = (page) => page.evaluate(() => document.activeElement?.blur());

/** Porta un elemento sotto le barre fisse in alto. */
const scrollTo = (locator, offset = 16) =>
  locator.evaluate((element, gap) => {
    window.scrollTo(0, element.getBoundingClientRect().top + window.scrollY - gap);
  }, offset);

/** Un documento inventato, disegnato nel browser: nessuna foto vera. */
async function fakeDocument(page) {
  const data = await page.evaluate(() => {
    const canvas = document.createElement("canvas");
    canvas.width = 1200;
    canvas.height = 768;
    const c = canvas.getContext("2d");
    c.fillStyle = "#565565";
    c.fillRect(0, 0, 1200, 768);
    c.fillStyle = "#e0e9f1";
    c.beginPath();
    c.roundRect(84, 60, 1032, 648, 36);
    c.fill();
    c.fillStyle = "#14181c";
    c.font = "bold 40px Consolas, monospace";
    c.fillText("DOCUMENTO DI PROVA", 132, 140);
    c.font = "34px Consolas, monospace";
    c.fillText("FAC-SIMILE - DATI INVENTATI", 132, 212);
    ["C<ITACA00000AA0<<<<<<<<<<<<<<<", "8005010M3105010ITA<<<<<<<<<<<6", "ROSSI<<MARIO<<<<<<<<<<<<<<<<<<"].forEach(
      (line, i) => c.fillText(line, 132, 540 + i * 56),
    );
    return canvas.toDataURL("image/png").split(",")[1];
  });
  return { name: "documento-di-prova.png", mimeType: "image/png", buffer: Buffer.from(data, "base64") };
}

async function tour(device, scheme) {
  const { context, page, errors } = await open(device, scheme);
  const mobile = device === MOBILE;
  const dark = scheme === "dark";
  const shot = async (number, name, options) => {
    if (dark && !DARK.includes(name)) return;
    await save(page, `${device.name}-${String(number).padStart(2, "0")}-${name}${dark ? "-scuro" : ""}.png`, options);
  };
  const button = (name, options) => page.getByRole("button", { name, ...options });
  const tab = (name) => page.getByRole("navigation").getByRole("button", { name, exact: true }).click();

  await page.getByText("Arrivi da inviare").waitFor();
  await page.getByText(/^Aggiornate /).waitFor();
  await shot(2, "home");

  // Nuovo arrivo
  await button(/Nuovo arrivo/).click();
  await page.getByRole("heading", { name: "Nuovo arrivo" }).waitFor();
  await shot(3, "nuovo-arrivo");

  await button("Continua", { exact: true }).click();
  await button(/Compila a mano/).waitFor();
  await page.getByText("Bozza salvata").waitFor();
  await shot(4, "documento");

  await page.getByTestId("gallery").setInputFiles(await fakeDocument(page));
  const download = button("Scarica (12 MB)");
  await download.waitFor();
  await page.getByText(/Modelli OCR:/).waitFor();
  await shot(5, "modelli-ocr");

  await download.click();
  await page.getByText("Lettura del documento…").waitFor();
  await shot(6, "lettura", { busy: true });

  await page.getByText("3 campi da controllare").waitFor();
  await page.waitForFunction(() => document.querySelector("#birth-comune")?.value.startsWith("ROMA"));
  await blur(page);
  // Il salvataggio della bozza parte poco dopo la lettura.
  await page.waitForTimeout(1500);
  await page.getByText("Bozza salvata").waitFor();
  await shot(7, "campi-letti");

  const place = page.locator("#doc-place");
  await place.click();
  await place.pressSequentially("rom");
  await page.getByRole("listbox").getByRole("option").first().waitFor();
  // Sul telefono il campo sale da sé in cima, sul computer va portato in vista.
  // La barra in alto qui non copre tutta la larghezza: la si allinea all'inizio di un campo,
  // così a fianco non restano controlli tagliati.
  if (!mobile) await scrollTo(page.locator("#citizenship"), 58);
  await shot(8, "autocompletamento");
  await page.getByRole("listbox").getByRole("option", { name: /^ROMA \(RM\)/ }).click();
  await blur(page);

  const next = page.locator("footer button.primary");
  while ((await next.innerText()).includes("Prossimo campo")) {
    await next.click();
    await page.waitForTimeout(200);
  }
  await next.click();

  // Riepilogo e invio
  await page.getByRole("heading", { name: "Riepilogo" }).waitFor();
  await page.getByText("Bozza salvata").waitFor();
  await page.waitForTimeout(500);
  await blur(page);
  await shot(9, "riepilogo");

  await button("Verifica", { exact: true }).click();
  await page.getByText("Verifica superata").waitFor();
  await page.waitForTimeout(300);
  await blur(page);
  await shot(10, "verifica");

  await page.locator("footer").getByRole("button", { name: "Invia", exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog.waitFor();
  // Il clic può far scorrere la pagina sotto la finestra di conferma.
  await page.evaluate(() => window.scrollTo(0, 0));
  await shot(11, "conferma");

  await dialog.getByRole("button", { name: "Invia", exact: true }).click();
  await page.getByText("La schedina è stata acquisita").waitFor();
  await blur(page);
  await shot(12, "inviato");

  // Elenco ed esito incerto
  await tab("Arrivi");
  await page.getByText("NERI MARIO").waitFor();
  await shot(13, "arrivi");

  await button(/NERI MARIO/).click();
  await page.getByText("Non sappiamo se l'invio è riuscito").waitFor();
  await shot(14, "esito-incerto");

  // Ricevute
  await tab("Ricevute");
  await page.getByText(/^Aggiornate /).waitFor();
  await button(/Apri la ricevuta del/).first().waitFor();
  await shot(15, "ricevute");

  if (mobile) {
    await button(/Apri la ricevuta del/).first().click();
    await page.getByRole("img", { name: "Pagina 1 di 1" }).waitFor();
    await shot(16, "ricevuta-pdf");
    await button("Chiudi", { exact: true }).click();
  }

  // Impostazioni
  await tab("Impostazioni");
  await page.getByText("Modelli installati").waitFor();
  await shot(17, "impostazioni");

  await button(/Case del Mare/).click();
  await page.getByRole("heading", { name: "Case del Mare" }).waitFor();
  await page.locator("#account-apartment option", { hasText: "CASA DEL MARE" }).first().waitFor({ state: "attached" });
  await shot(18, "account");
  await button("Indietro").click();

  await page.getByRole("heading", { name: "Impostazioni" }).waitFor();
  await page.getByRole("img", { name: "Martini Multimedia" }).waitFor();
  // Questi blocchi arrivano dopo e allungano la pagina.
  await page.getByText("Modelli installati").waitFor();
  await page.getByText("Notifiche non attive su questo dispositivo").waitFor();
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  await blur(page);
  await shot(20, "informazioni");

  // Primo avvio: ci si arriva eliminando gli account finti.
  if (!dark) {
    for (const account of ["B&B Le Prove", "Case del Mare"]) {
      await button(new RegExp(account)).click();
      await button("Elimina l'account").click();
      await page.getByRole("dialog").getByRole("button", { name: "Elimina", exact: true }).click();
    }
    await page.getByRole("heading", { name: "Collega Alloggiati Web" }).waitFor();
    await blur(page);
    await shot(1, "primo-avvio");
  }

  await context.close();
  return errors;
}

/** Solo sul computer: sul telefono l'app non si aggiorna da sé. */
async function update() {
  const { context, page, errors } = await open(DESKTOP, "light", () =>
    localStorage.setItem("mock-update", "available"),
  );
  await page.getByRole("button", { name: "Aggiorna e riavvia" }).waitFor();
  await page.getByText(/^Aggiornate /).waitFor();
  await save(page, "desktop-19-aggiornamento.png");
  await context.close();
  return errors;
}

// Porta propria: se 1420 è già occupata, `strictPort: false` passa alla successiva.
const server = await createServer({
  root,
  configFile: join(root, "vite.config.js"),
  mode: "mock",
  logLevel: "warn",
  server: { port: 1431, strictPort: false },
});

try {
  await server.listen();
  url = server.resolvedUrls.local[0];
  browser = await chromium.launch({ channel: "msedge", headless: true });

  await mkdir(out, { recursive: true });
  for (const file of await readdir(out))
    if (/^(mobile|desktop)-.*\.png$/.test(file)) await rm(join(out, file));

  const errors = [];
  for (const device of [MOBILE, DESKTOP])
    for (const scheme of ["light", "dark"]) errors.push(...(await tour(device, scheme)));
  errors.push(...(await update()));

  if (errors.length) throw new Error(`Errori nella pagina:\n${errors.join("\n")}`);
} finally {
  await browser?.close();
  await server.close();
}
