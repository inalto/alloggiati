<script lang="ts">
  import { tick } from "svelte";
  import { openDownloads } from "../lib/api";
  import { nav } from "../lib/nav.svelte";
  import { ui } from "../lib/ui.svelte";
  import { installStep, percent } from "../lib/updates";
  import { updates } from "../lib/updates.svelte";

  let { onlater }: { /** Mostra anche "Più tardi". */ onlater?: () => void } = $props();

  const done = $derived(percent(updates.progress));

  let box: HTMLElement | undefined = $state();
  let action: HTMLElement | undefined = $state();

  /** Il pulsante premuto sparisce: senza spostarlo, il focus tornerebbe all'inizio della pagina. */
  async function install() {
    const finished = updates.install();
    await tick();
    box?.focus({ preventScroll: true });
    await finished;
    await tick();
    if (document.activeElement === box) action?.focus();
  }

  async function openPage() {
    try {
      await openDownloads();
    } catch (error) {
      ui.fail(error);
    }
  }
</script>

<div class="update" bind:this={box} role="group" aria-label="Aggiornamento dell'app" tabindex="-1">
  <!-- Sempre presente: i lettori di schermo annunciano solo ciò che cambia al suo interno. -->
  <p role="status">{updates.installing ? installStep(updates.progress) : ""}</p>
  {#if updates.installing}
    <progress max="100" value={done ?? undefined} aria-label="Avanzamento dell'aggiornamento"></progress>
    {#if done !== null && done < 100}<p class="small muted" aria-hidden="true">{done}%</p>{/if}
  {:else if updates.info}
    {#if updates.installError}<p class="error-text" role="alert">{updates.installError}</p>{/if}
    {#if !updates.info.canInstall}
      <p class="small">Questa installazione non si aggiorna da sola: scarica la nuova versione e installala.</p>
    {/if}
    <div class="actions">
      {#if updates.info.canInstall}
        <button
          type="button"
          class="btn primary"
          bind:this={action}
          disabled={nav.locked}
          onclick={install}
        >
          {updates.installError ? "Riprova" : "Aggiorna e riavvia"}
        </button>
      {/if}
      {#if !updates.info.canInstall || updates.installError}
        <button type="button" class="btn" onclick={openPage}>Apri la pagina dei download</button>
      {/if}
      {#if onlater}
        <button type="button" class="btn plain" onclick={onlater}>Più tardi</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .update {
    display: grid;
    gap: 0.5rem;
    min-width: 0;
  }

  .update:focus {
    outline: none;
  }

  /* Fuori dalla griglia ma non `display: none`, che la toglierebbe ai lettori di schermo. */
  [role="status"]:empty {
    position: absolute;
  }
</style>
