<!-- Stato delle ricevute dell'account scelto e sincronizzazione a mano. -->
<script lang="ts">
  import { syncNow, syncStatus, type AccountSync, type SyncStatus } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import Notice from "../components/Notice.svelte";
  import { app } from "../lib/app.svelte";
  import { formatInstant, plural } from "../lib/format";
  import { Loader } from "../lib/loader.svelte";
  import { nav } from "../lib/nav.svelte";
  import { toUiError } from "../lib/api";

  let { accountId }: { accountId: number } = $props();

  const status = new Loader<SyncStatus>();
  let syncing = $state(false);
  let outcome = $state<{ text: string; bad: boolean } | null>(null);

  $effect(() => {
    void app.revision;
    const id = accountId;
    void status.run(() => syncStatus(id));
  });

  $effect(() => {
    void accountId;
    outcome = null;
  });

  function describe(sync: AccountSync | undefined): { text: string; bad: boolean } {
    if (!sync) return { text: "Nessun risultato", bad: true };
    if (sync.error) return { text: sync.error.message, bad: true };
    const { downloaded = 0, failed = 0, complete = true } = sync.report ?? {};
    const got = downloaded
      ? plural(downloaded, "ricevuta scaricata", "ricevute scaricate")
      : "Nessuna nuova ricevuta";
    if (!complete) return { text: `${got}. Servizio non raggiungibile: riprova più tardi`, bad: true };
    if (failed) return { text: `${got}, ${plural(failed, "non riuscita", "non riuscite")}`, bad: true };
    return { text: got, bad: false };
  }

  async function sync() {
    syncing = true;
    outcome = null;
    const id = accountId;
    try {
      const [result] = await syncNow(id);
      if (id === accountId) outcome = describe(result);
    } catch (error) {
      outcome = { text: toUiError(error).message, bad: true };
    } finally {
      syncing = false;
      app.changed();
    }
  }

  const summary = $derived.by(() => {
    const s = status.data;
    if (!s) return status.error?.message ?? "Caricamento…";
    if (s.lastSuccess) return `Aggiornate ${formatInstant(s.lastSuccess, app.today)}`;
    return "Mai sincronizzate";
  });
  const automatic = $derived.by(() => {
    if (!app.settings?.autoSync) return "Scaricamento automatico disattivato";
    const hour = String(app.settings.syncHour).padStart(2, "0");
    return app.mobile
      ? `Scaricamento automatico all'apertura dell'app, dalle ${hour}:00`
      : `Scaricamento automatico ogni giorno dalle ${hour}:00`;
  });
</script>

{#if status.data?.paused}
  <Notice tone="bad" title="Scaricamento delle ricevute sospeso">
    <p>Il portale ha rifiutato le credenziali. Aggiorna password e WSKEY per riprendere.</p>
    {#snippet actions()}
      <button
        class="btn"
        type="button"
        disabled={nav.locked}
        onclick={() => nav.go({ view: "account", id: accountId })}
      >
        Aggiorna le credenziali
      </button>
    {/snippet}
  </Notice>
{:else}
  <div class="card">
    <div>
      <p class="title">{summary}</p>
      <p class="small muted">{automatic}</p>
      {#if status.data?.lastError && !outcome}
        <p class="error-text">Ultimo tentativo: {status.data.lastError}</p>
      {/if}
    </div>
    <div class="actions">
      <button class="btn" type="button" disabled={syncing} onclick={sync}>
        {#if syncing}<span class="spinner"></span>Scarico…{:else}<Icon name="sync" size={20} />Sincronizza
          ora{/if}
      </button>
    </div>
    <p class={["outcome", { "error-text": outcome?.bad }]} role="status">{outcome?.text ?? ""}</p>
  </div>
{/if}

<style>
  .title {
    font-weight: 600;
  }

  .outcome:empty {
    display: none;
  }
</style>
