<!-- Primo avvio: accesso al portale, lettura dei documenti, notifiche. -->
<script lang="ts">
  import {
    notificationsPermitted,
    ocrStatus,
    requestNotifications,
    type Account,
  } from "../lib/api";
  import ModelsDownload from "../components/ModelsDownload.svelte";
  import Notice from "../components/Notice.svelte";
  import UpdateActions from "../components/UpdateActions.svelte";
  import { app } from "../lib/app.svelte";
  import { nav } from "../lib/nav.svelte";
  import { ui } from "../lib/ui.svelte";
  import { updates } from "../lib/updates.svelte";
  import AccountForm from "./AccountForm.svelte";

  type Step = "account" | "scan" | "notify";
  const NUMBER: Record<Step, number> = { account: 1, scan: 2, notify: 3 };

  let step = $state<Step>("account");
  let saved = $state.raw<Account | null>(null);
  let heading: HTMLHeadingElement | undefined = $state();

  function show(next: Step) {
    step = next;
    scrollTo(0, 0);
    heading?.focus({ preventScroll: true });
  }

  async function afterAccount() {
    const ready = await ocrStatus().then(
      (s) => s.modelsPresent,
      () => false,
    );
    if (ready) await afterScan();
    else show("scan");
  }

  async function afterScan() {
    const from = step;
    const permitted = await notificationsPermitted().catch(() => true);
    // Nel frattempo può essere arrivato anche l'altro modo di proseguire.
    if (step !== from) return;
    if (permitted) finish();
    else show("notify");
  }

  async function allow() {
    try {
      if (!(await requestNotifications())) {
        ui.toast("Notifiche non attive: puoi riprovare dalle impostazioni", "error");
      }
    } catch (error) {
      ui.fail(error);
    }
    finish();
  }

  function finish() {
    if (!app.onboarding) return;
    nav.replace({ view: "home" });
    app.onboarding = false;
  }
</script>

<div class="page">
  <header>
    <p class="muted">Primo avvio, passo {NUMBER[step]} di 3</p>
    <progress max="3" value={NUMBER[step]} aria-hidden="true"></progress>
    <h1 tabindex="-1" bind:this={heading}>
      {#if step === "account"}Collega Alloggiati Web
      {:else if step === "scan"}Lettura dei documenti
      {:else}Notifiche{/if}
    </h1>
  </header>

  <!-- Chi installa una versione vecchia lo scopre subito, prima di inserire le credenziali. -->
  {#if !app.mobile}
    {const news = $derived(updates.inHome && updates.info ? `È disponibile la versione ${updates.info.version}` : "")}
    <p class="sr-only" role="status">{news}</p>
    {#if news}
      <Notice title={news}>
        <UpdateActions onlater={() => updates.postpone()} />
      </Notice>
    {/if}
  {/if}

  {#if step === "account"}
    <p>Servono le credenziali del portale della Polizia di Stato e la chiave per il servizio web.</p>
    <div class="card">
      <AccountForm account={null} onsaved={(a) => (saved = a)} onverified={afterAccount} />
    </div>
    {#if saved}
      <button type="button" class="btn plain" onclick={afterAccount}>Continua senza provare l'accesso</button>
    {/if}
  {:else if step === "scan"}
    <div class="card">
      <p>
        Fotografi il documento e l'app compila i campi. La lettura avviene su questo dispositivo: la foto
        non viene salvata né inviata.
      </p>
      <p>Serve scaricare una volta i modelli di riconoscimento del testo.</p>
      <ModelsDownload ondone={afterScan} />
    </div>
    <button type="button" class="btn plain" onclick={afterScan}>Più tardi</button>
  {:else}
    <div class="card">
      <p>L'app ti avvisa se un arrivo non è stato inviato in tempo e quando scarica le ricevute.</p>
      <button type="button" class="btn primary" onclick={allow}>Attiva le notifiche</button>
    </div>
    <button type="button" class="btn plain" onclick={finish}>Non ora</button>
  {/if}
</div>

<style>
  header {
    display: grid;
    gap: 0.625rem;
  }
</style>
