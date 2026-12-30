<script lang="ts">
  import Switch from "../components/Switch.svelte";
  import UpdateActions from "../components/UpdateActions.svelte";
  import { app } from "../lib/app.svelte";
  import { dateInRome, formatDay } from "../lib/format";
  import { nav } from "../lib/nav.svelte";
  import { updates } from "../lib/updates.svelte";

  const outcome = $derived.by(() => {
    if (updates.checking) return "Controllo in corso…";
    if (updates.info) return `È disponibile la versione ${updates.info.version}`;
    return updates.upToDate ? "Hai già la versione più recente" : "";
  });
</script>

<div class="updates">
  <!-- Durante il controllo il pulsante non è `disabled`, altrimenti perderebbe il focus. -->
  <div class="head">
    <p><strong>Versione {app.info?.version}</strong></p>
    {#if !updates.installing}
      <button
        type="button"
        class="btn"
        disabled={nav.locked}
        aria-disabled={updates.checking}
        onclick={() => updates.check()}
      >
        {#if updates.checking}<span class="spinner"></span>{/if}
        {updates.checkError ? "Riprova" : "Cerca aggiornamenti"}
      </button>
    {/if}
  </div>
  {#if updates.checkError}<p class="error-text" role="alert">{updates.checkError}</p>{/if}
  <p role="status">{outcome}</p>
  {#if updates.info && !updates.checking}
    {#if updates.info.date}
      <p class="small muted">Pubblicata: {formatDay(dateInRome(updates.info.date), app.today)}</p>
    {/if}
    {#if updates.info.notes}
      <details>
        <summary>Novità</summary>
        <p class="notes break">{updates.info.notes}</p>
      </details>
    {/if}
    <UpdateActions />
  {/if}
</div>
{#if app.settings}
  <Switch
    label="Cerca aggiornamenti automaticamente"
    hint="Una volta al giorno, su GitHub. L'installazione parte solo quando lo decidi tu"
    checked={app.settings.checkUpdates}
    onchange={(checkUpdates) => app.updateSettings({ checkUpdates })}
  />
{/if}

<style>
  .updates {
    display: grid;
    gap: 0.5rem;
    min-width: 0;
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
  }

  /* Fuori dalla griglia ma non `display: none`, che la toglierebbe ai lettori di schermo. */
  [role="status"]:empty {
    position: absolute;
  }

  summary {
    display: list-item;
    padding: 0.75rem 0;
    font-weight: 600;
    cursor: pointer;
  }

  .notes {
    white-space: pre-line;
  }
</style>
