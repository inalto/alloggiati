<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  type Tone = "info" | "warn" | "bad" | "good";
  let {
    tone = "info",
    title,
    children,
    actions,
    live = false,
  }: {
    tone?: Tone;
    title?: string;
    children?: Snippet;
    actions?: Snippet;
    /** Da annunciare quando compare. */
    live?: boolean;
  } = $props();

  const ICONS: Record<Tone, IconName> = { info: "info", warn: "alert", bad: "alert", good: "ok" };
</script>

<div class="notice {tone}" role={live ? (tone === "bad" ? "alert" : "status") : undefined}>
  <Icon name={ICONS[tone]} size={22} />
  <div class="body">
    {#if title}<p class="title">{title}</p>{/if}
    {@render children?.()}
    {#if actions}<div class="actions">{@render actions()}</div>{/if}
  </div>
</div>

<style>
  .notice {
    display: flex;
    gap: 0.75rem;
    padding: 0.875rem 1rem;
    border-radius: var(--radius-small);
    background: var(--brand-soft);
  }

  .notice > :global(svg) {
    color: var(--brand);
  }

  .warn {
    background: var(--warn-soft);
  }
  .warn > :global(svg),
  .warn .title {
    color: var(--warn);
  }

  .bad {
    background: var(--bad-soft);
  }
  .bad > :global(svg),
  .bad .title {
    color: var(--bad);
  }

  .good {
    background: var(--good-soft);
  }
  .good > :global(svg),
  .good .title {
    color: var(--good);
  }

  .body {
    display: grid;
    flex: 1;
    gap: 0.375rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .title {
    font-weight: 700;
  }

  .actions {
    margin-top: 0.375rem;
  }
</style>
