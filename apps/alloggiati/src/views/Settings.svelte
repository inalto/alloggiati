<script lang="ts">
  import logo from "../assets/martini-multimedia.svg";
  import logoLight from "../assets/martini-multimedia-chiaro.svg";
  import {
    deleteOcrModels,
    getAutostart,
    listEvents,
    notificationsPermitted,
    ocrStatus,
    ollamaAvailable,
    pickReceiptsDir,
    requestNotifications,
    resetReceiptsDir,
    setAutostart,
    toUiError,
    type LogEvent,
    type OcrStatus,
    type Settings,
  } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import ModelsDownload from "../components/ModelsDownload.svelte";
  import Notice from "../components/Notice.svelte";
  import Switch from "../components/Switch.svelte";
  import TextField from "../components/TextField.svelte";
  import { app } from "../lib/app.svelte";
  import { formatInstant } from "../lib/format";
  import { Loader } from "../lib/loader.svelte";
  import { nav } from "../lib/nav.svelte";
  import { isPlainHttp, remoteHost } from "../lib/ollama";
  import { ui } from "../lib/ui.svelte";
  import UpdateSettings from "./UpdateSettings.svelte";

  const EVENTS = 30;
  const HOURS = Array.from({ length: 24 }, (_, hour) => hour);

  let autostart = $state(false);
  let permitted = $state<boolean | null>(null);
  let ocr = $state.raw<OcrStatus | null>(null);
  let ollamaTest = $state<{ text: string; ok: boolean } | "running" | null>(null);
  // Solo all'apertura: salvare un campo non deve richiudere la sezione.
  let ntfyOpen = $state(app.settings?.ntfyTopic != null);
  let ollamaOpen = $state(app.settings?.ollamaEnabled ?? false);
  const events = new Loader<LogEvent[]>();

  const ignore = () => undefined;
  if (!app.mobile) getAutostart().then((on) => (autostart = on), ignore);
  notificationsPermitted().then((on) => (permitted = on), ignore);
  refreshOcr();

  $effect(() => {
    void app.revision;
    void events.run(() => listEvents(EVENTS));
  });

  function refreshOcr() {
    ocrStatus().then((status) => (ocr = status), ignore);
  }

  const update = (patch: Partial<Settings>) => app.updateSettings(patch);

  async function updateText(patch: Partial<Settings>) {
    if (await update(patch)) ui.toast("Salvato");
  }

  /** La cartella la salva Rust: qui si rileggono soltanto i valori nuovi. */
  async function changeFolder(change: () => Promise<Settings | null>) {
    try {
      if ((await change()) === null) return;
      await app.reloadSettings();
      await app.refreshInfo();
    } catch (error) {
      ui.fail(error);
    }
  }

  async function toggleAutostart(enabled: boolean) {
    try {
      await setAutostart(enabled);
      autostart = enabled;
    } catch (error) {
      ui.fail(error);
    }
  }

  async function allowNotifications() {
    try {
      permitted = await requestNotifications();
      if (!permitted) ui.toast("Permesso negato: attivalo dalle impostazioni del sistema", "error");
    } catch (error) {
      ui.fail(error);
    }
  }

  async function removeModels() {
    try {
      await deleteOcrModels();
    } catch (error) {
      ui.fail(error);
    }
    refreshOcr();
  }

  /** Nome lungo e casuale: chi lo conosce può leggere gli avvisi. */
  function randomTopic(): string {
    const bytes = crypto.getRandomValues(new Uint8Array(10));
    return `alloggiati-${Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("")}`;
  }

  async function toggleOllama(ollamaEnabled: boolean) {
    const host = remoteHost(app.settings?.ollamaUrl ?? "");
    if (ollamaEnabled && host && !(await confirmRemote(host))) return false;
    return update({ ollamaEnabled });
  }

  const confirmRemote = (host: string) =>
    ui.confirm({
      title: "Inviare le foto a un altro computer?",
      text: `Le foto dei documenti saranno inviate a ${host}. Usalo solo se quel computer è tuo e la rete è fidata.`,
      confirm: "Attiva",
      danger: true,
    });

  async function changeOllamaUrl(url: string) {
    const host = remoteHost(url);
    // Un indirizzo nuovo fuori da questo computer va accettato di nuovo.
    const accepted = !app.settings?.ollamaEnabled || !host || (await confirmRemote(host));
    ollamaTest = null;
    await updateText({ ollamaUrl: url, ...(accepted ? {} : { ollamaEnabled: false }) });
  }

  async function testOllama() {
    if (!app.settings) return;
    ollamaTest = "running";
    try {
      const ok = await ollamaAvailable(app.settings.ollamaUrl, app.settings.ollamaModel);
      ollamaTest = ok
        ? { ok, text: "Ollama risponde e il modello è disponibile" }
        : { ok, text: "Ollama non risponde o il modello non è installato" };
    } catch (error) {
      ollamaTest = { ok: false, text: toUiError(error).message };
    }
  }

  const ollamaHost = $derived(remoteHost(app.settings?.ollamaUrl ?? ""));
</script>

<div class="page">
  <header class="page-head"><h1 tabindex="-1">Impostazioni</h1></header>

  <section class="section" aria-labelledby="accounts-title">
    <h2 id="accounts-title">Account</h2>
    <ul class="rows">
      {#each app.accounts as account (account.id)}
        <li>
          <button
            type="button"
            class="row"
            disabled={nav.locked}
            onclick={() => nav.go({ view: "account", id: account.id })}
          >
            <span class="row-main">
              <span class="row-title">{account.label}</span>
              <span class="small muted">
                {account.username}{account.kind === "apartments" ? ", più appartamenti" : ""}
              </span>
            </span>
            <Icon name="next" size={20} />
          </button>
        </li>
      {/each}
      <li>
        <button
          type="button"
          class="row add"
          disabled={nav.locked}
          onclick={() => nav.go({ view: "account", id: 0 })}
        >
          <Icon name="plus" />Aggiungi un account
        </button>
      </li>
    </ul>
  </section>

  {#if app.settings}
    {const settings = $derived(app.settings)}
    <section class="section" aria-labelledby="receipts-title">
      <h2 id="receipts-title">Ricevute</h2>
      <div class="card">
        <Switch
          label="Scarica da solo"
          hint={app.mobile ? "Quando apri l'app, una volta al giorno" : "Ogni giorno, se l'app è aperta o nell'area di notifica"}
          checked={settings.autoSync}
          onchange={(autoSync) => update({ autoSync })}
        />
        {#if settings.autoSync}
          <div class="inline">
            <label class="label" for="sync-hour">Non prima delle</label>
            <select
              id="sync-hour"
              class="input"
              value={settings.syncHour}
              onchange={(e) => update({ syncHour: Number(e.currentTarget.value) })}
            >
              {#each HOURS as hour (hour)}
                <option value={hour}>{String(hour).padStart(2, "0")}:00</option>
              {/each}
            </select>
          </div>
        {/if}
        {#if !app.mobile}
          <div class="field">
            <p class="label">Cartella</p>
            <p class="small muted break">{settings.receiptsDir ?? app.info?.receiptsDir}</p>
            <div class="actions">
              <button type="button" class="btn" onclick={() => changeFolder(pickReceiptsDir)}>
                <Icon name="folder" size={20} />Cambia cartella
              </button>
              {#if settings.receiptsDir}
                <button type="button" class="btn plain" onclick={() => changeFolder(resetReceiptsDir)}>
                  Usa quella predefinita
                </button>
              {/if}
            </div>
          </div>
        {/if}
        <Switch
          label="Cancella i dati degli ospiti quando non servono più"
          hint="Dopo la ricevuta, come chiede la legge: resta la ricevuta, da conservare per 5 anni. Gli arrivi mai inviati perdono i dati dopo 7 giorni; quelli con esito incerto li tengono finché non lo chiarisci."
          checked={settings.purgeAfterReceipt}
          onchange={(purgeAfterReceipt) => update({ purgeAfterReceipt })}
        />
      </div>
    </section>

    {#if !app.mobile}
      <section class="section" aria-labelledby="startup-title">
        <h2 id="startup-title">Avvio</h2>
        <div class="card">
          <Switch
            label="Apri all'accensione del computer"
            hint="Resta nell'area di notifica e scarica le ricevute"
            checked={autostart}
            onchange={toggleAutostart}
          />
        </div>
      </section>
    {/if}

    <section class="section" aria-labelledby="notify-title">
      <h2 id="notify-title">Notifiche</h2>
      <div class="card">
        {#if permitted === false}
          <Notice tone="warn" title="Notifiche non attive su questo dispositivo">
            {#snippet actions()}
              <button type="button" class="btn" onclick={allowNotifications}>Attiva</button>
            {/snippet}
          </Notice>
        {/if}
        <Switch
          label="Ricevute scaricate"
          checked={settings.notifyReceipts}
          onchange={(notifyReceipts) => update({ notifyReceipts })}
        />
        <Switch
          label="Promemoria"
          hint="Arrivi da inviare, esiti incerti, ricevute mancanti"
          checked={settings.notifyReminders}
          onchange={(notifyReminders) => update({ notifyReminders })}
        />
        <details bind:open={ntfyOpen}>
          <summary>Avvisi anche su altri dispositivi con ntfy</summary>
          <div class="details">
            <p class="small muted">
              Installa l'app ntfy sul telefono e iscriviti allo stesso argomento. Gli avvisi non contengono
              dati degli ospiti, ma chi conosce il nome dell'argomento può leggerli.
            </p>
            <TextField
              id="ntfy-topic"
              label="Argomento"
              placeholder="Vuoto: disattivato"
              value={settings.ntfyTopic ?? ""}
              onchange={(v) => updateText({ ntfyTopic: v.trim() || null })}
            />
            {#if settings.ntfyTopic === null}
              <button type="button" class="btn" onclick={() => updateText({ ntfyTopic: randomTopic() })}>
                Crea un argomento difficile da indovinare
              </button>
            {/if}
            <TextField
              id="ntfy-server"
              label="Server"
              inputmode="url"
              value={settings.ntfyServer}
              onchange={(v) => updateText({ ntfyServer: v })}
            />
          </div>
        </details>
      </div>
    </section>

    <section class="section" aria-labelledby="scan-title">
      <h2 id="scan-title">Lettura dei documenti</h2>
      <div class="card">
        <Switch
          label="Leggi i documenti dalle foto"
          hint={settings.ollamaEnabled && ollamaHost
            ? `Le foto vengono inviate anche a ${ollamaHost}. Su questo dispositivo non vengono salvate`
            : "Tutto su questo dispositivo: le foto non vengono salvate"}
          checked={settings.ocrEnabled}
          onchange={(ocrEnabled) => update({ ocrEnabled })}
        />
        {#if ocr && settings.ocrEnabled}
          {#if ocr.modelsPresent}
            <div class="field">
              <p><strong>Modelli installati</strong></p>
              <p class="small muted">{ocr.attribution}</p>
              <div class="actions">
                <button type="button" class="btn" onclick={removeModels}>Elimina i modelli</button>
              </div>
            </div>
          {:else}
            <div class="field">
              <p><strong>Modelli da scaricare</strong></p>
              <ModelsDownload ondone={refreshOcr} />
            </div>
          {/if}
        {/if}
        <details bind:open={ollamaOpen}>
          <summary>Aiuto da un modello Ollama (avanzato)</summary>
          <div class="details">
            <p class="small muted">
              Propone i campi che la lettura normale non trova. È più lento e i suoi dati sono sempre da
              controllare.
            </p>
            <Switch label="Usa Ollama" checked={settings.ollamaEnabled} onchange={toggleOllama} />
            {#if ollamaHost}
              <Notice tone="warn" title="Con Ollama le foto escono da questo dispositivo">
                <p>
                  Le foto dei documenti andrebbero a {ollamaHost}{isPlainHttp(settings.ollamaUrl)
                    ? ", senza cifratura"
                    : ""}. Usalo solo se quel computer è tuo e la rete è fidata.
                </p>
              </Notice>
            {/if}
            <TextField
              id="ollama-url"
              label="Indirizzo"
              inputmode="url"
              value={settings.ollamaUrl}
              onchange={changeOllamaUrl}
            />
            <TextField
              id="ollama-model"
              label="Modello"
              value={settings.ollamaModel}
              onchange={(v) => {
                ollamaTest = null;
                void updateText({ ollamaModel: v });
              }}
            />
            <div class="actions">
              <button type="button" class="btn" disabled={ollamaTest === "running"} onclick={testOllama}>
                {ollamaTest === "running" ? "Provo…" : "Prova il collegamento"}
              </button>
            </div>
            <p role="status" class="small">
              {#if ollamaTest && ollamaTest !== "running"}
                <span class={ollamaTest.ok ? "" : "error-text"}>{ollamaTest.text}</span>
              {/if}
            </p>
          </div>
        </details>
      </div>
    </section>
  {/if}

  <section class="section" aria-labelledby="info-title">
    <h2 id="info-title">Informazioni</h2>
    <div class="card">
      {#if !app.mobile}<UpdateSettings />{/if}
      <details>
        <summary>Registro attività</summary>
        {#if events.data?.length}
          <ul class="log">
            {#each events.data as event, index (event.id ?? index)}
              <li>
                <span class="small muted">
                  {formatInstant(event.at, app.today)}{event.accountId !== null && app.accounts.length > 1
                    ? `, ${app.accountLabel(event.accountId)}`
                    : ""}
                </span>
                <span class={{ "error-text": event.level === "error" }}>{event.message}</span>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="muted">{events.error?.message ?? "Nessuna attività registrata."}</p>
        {/if}
      </details>
      {#if app.mobile}
        <p class="small muted">Versione {app.info?.version}</p>
      {:else if app.info?.dataDir}
        <p class="small muted break">Dati: {app.info.dataDir}</p>
      {/if}
      <address class="maker">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset={logoLight} />
          <img src={logo} alt="Martini Multimedia" width="122" height="50" />
        </picture>
        <p class="small muted">
          Realizzata da Martini Multimedia s.a.s.<br />
          Fraz. Le Ronc Dessous, 15, 11020 Saint-Vincent (AO)<br />
          Tel. +39 0166 51 36 40, martini-multimedia.net<br />
          P. IVA IT01099890079
        </p>
      </address>
    </div>
  </section>
</div>

<style>
  .maker {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.75rem 1rem;
    margin-top: 1rem;
    padding-top: 1rem;
    border-top: 1px solid var(--line);
    font-style: normal;
  }

  .maker img {
    display: block;
    width: 7.625rem;
    height: auto;
  }

  .maker p {
    margin: 0;
  }
  .add {
    color: var(--brand);
    font-weight: 600;
  }

  .inline {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }

  .inline select {
    width: auto;
  }

  summary {
    display: list-item;
    padding: 0.75rem 0;
    font-weight: 600;
    cursor: pointer;
  }

  .details {
    display: grid;
    gap: 1rem;
    padding-top: 0.25rem;
  }

  .log {
    display: grid;
    gap: 0.75rem;
  }

  .log li {
    display: grid;
  }
</style>
