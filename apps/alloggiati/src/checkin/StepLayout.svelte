<!-- Contenuto che scorre e pulsanti sempre a portata di pollice. -->
<script lang="ts">
  import type { Snippet } from "svelte";

  let { children, footer }: { children: Snippet; footer: Snippet } = $props();
</script>

<div class="page">{@render children()}</div>
<footer>
  <div>{@render footer()}</div>
</footer>

<style>
  .page {
    flex: 1;
    padding-top: 0.75rem;
  }

  footer {
    position: sticky;
    z-index: 5;
    bottom: 0;
    padding: 0.75rem 1rem calc(0.75rem + var(--safe-bottom));
    border-top: 1px solid var(--line);
    background: var(--surface);
  }

  /* Con la tastiera aperta coprirebbe il campo e l'elenco dei suggerimenti. */
  @media (max-height: 520px) {
    footer {
      position: static;
    }
  }

  footer > div {
    display: grid;
    gap: 0.5rem;
    max-width: 42rem;
    margin: 0 auto;
  }

  @media (min-width: 900px) {
    footer {
      padding-inline: 2rem;
    }

    footer > div {
      max-width: 44rem;
      margin: 0;
    }
  }
</style>
