<!-- Etichetta, segnale "da controllare" ed errore attorno a un controllo. -->
<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    id,
    label,
    check = false,
    error = null,
    hint,
    group = false,
    children,
  }: {
    id: string;
    label: string;
    check?: boolean;
    error?: string | null;
    hint?: string;
    /** Più pulsanti invece di un solo controllo. */
    group?: boolean;
    children: Snippet<[{ describedby: string | undefined }]>;
  } = $props();

  const describedby = $derived(
    [check && `${id}-check`, hint && `${id}-hint`, error && `${id}-error`]
      .filter(Boolean)
      .join(" ") || undefined,
  );
</script>

<div
  class="field"
  role={group ? "radiogroup" : undefined}
  aria-labelledby={group ? `${id}-label` : undefined}
  aria-describedby={group ? describedby : undefined}
  aria-invalid={group && error ? "true" : undefined}
>
  <div class="field-head">
    {#if group}
      <span class="label" id="{id}-label">{label}</span>
    {:else}
      <label class="label" for={id}>{label}</label>
    {/if}
    {#if check}<span class="check-tag" id="{id}-check">Da controllare</span>{/if}
  </div>
  {@render children({ describedby })}
  {#if hint}<p class="small muted" id="{id}-hint">{hint}</p>{/if}
  {#if error}<p class="error-text" id="{id}-error">{error}</p>{/if}
</div>
