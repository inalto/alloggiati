<script lang="ts">
  import { onDestroy } from "svelte";
  import {
    downloadOcrModels,
    ocrStatus,
    onOcrProgress,
    toUiError,
    type OcrProgress,
    type OcrStatus,
  } from "../lib/api";

  let { ondone }: { ondone?: () => void } = $props();

  const POLL_MS = 1500;
  let status = $state.raw<OcrStatus | null>(null);
  let progress = $state.raw<OcrProgress | null>(null);
  let running = $state(false);
  let error = $state<string | null>(null);
  /** Lo scaricamento continua anche se si cambia schermata, ma non deve più agire qui. */
  let gone = false;
  onDestroy(() => (gone = true));

  $effect(() => {
    let stop: (() => void) | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    onOcrProgress((p) => (progress = p)).then(
      (unlisten) => (gone ? unlisten() : (stop = unlisten)),
      () => undefined,
    );
    /** Lo scaricamento può essere partito da un'altra schermata. */
    async function refresh(following = false) {
      try {
        const current = await ocrStatus();
        if (gone) return;
        status = current;
        if (current.downloading) timer = setTimeout(() => refresh(true), POLL_MS);
        else if (following && current.modelsPresent) ondone?.();
      } catch (e) {
        error = toUiError(e).message;
      }
    }
    void refresh();
    return () => {
      stop?.();
      clearTimeout(timer);
    };
  });

  const busy = $derived(running || (status?.downloading ?? false));
  const percent = $derived.by(() => {
    if (!progress?.total) return null;
    // La maggior parte del peso è nell'ultimo file: meglio indicare anche quale.
    return Math.round((100 * progress.downloaded) / progress.total);
  });

  async function download() {
    running = true;
    error = null;
    progress = null;
    try {
      await downloadOcrModels();
      if (!gone) ondone?.();
    } catch (e) {
      error = toUiError(e).message;
    } finally {
      running = false;
    }
  }
</script>

<div class="models">
  {#if busy}
    <p role="status">
      Scaricamento{progress ? `: file ${progress.index + 1} di ${progress.count}` : "…"}
    </p>
    <progress max="100" value={percent ?? undefined} aria-label="Avanzamento dello scaricamento"></progress>
  {:else}
    <button type="button" class="btn primary" onclick={download}>
      {error ? "Riprova a scaricare" : "Scarica (12 MB)"}
    </button>
  {/if}
  {#if error}<p class="error-text" role="alert">{error}</p>{/if}
  {#if status}<p class="small muted">{status.attribution}</p>{/if}
</div>

<style>
  .models {
    display: grid;
    gap: 0.5rem;
    justify-items: start;
  }

  p,
  progress {
    width: 100%;
  }
</style>
