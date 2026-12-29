<!-- Esito schedina per schedina. -->
<script lang="ts">
  import type { RowReport } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import { rowMessage } from "../lib/format";

  let {
    rows,
    nameOf,
    accepted,
    onfix,
  }: {
    rows: RowReport[];
    nameOf: (index: number) => string;
    /** Testo per le schedine a posto. */
    accepted: string;
    onfix?: (index: number) => void;
  } = $props();
</script>

<ul class="rows">
  {#each rows as row (row.index)}
    <li class="row">
      <span class={["icon", { bad: !row.ok }]}><Icon name={row.ok ? "ok" : "close"} /></span>
      <span class="row-main">
        <span class="row-title">{nameOf(row.index)}</span>
        {#if row.ok}
          <span class="small muted">{accepted}</span>
        {:else}
          <span class="error-text">{rowMessage(row)}</span>
          {#if row.error?.code}<span class="small muted">Codice {row.error.code}</span>{/if}
        {/if}
      </span>
      {#if !row.ok && onfix}
        <button
          type="button"
          class="btn"
          aria-label="Correggi {nameOf(row.index)}"
          onclick={() => onfix(row.index)}>Correggi</button
        >
      {/if}
    </li>
  {/each}
</ul>

<style>
  .icon {
    display: flex;
    color: var(--good);
  }

  .bad {
    color: var(--bad);
  }
</style>
