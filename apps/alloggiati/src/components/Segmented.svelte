<script lang="ts" generics="T extends string">
  import Field from "./Field.svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  let {
    id,
    label,
    value,
    options,
    onchange,
    check = false,
    error = null,
    hint,
    stacked = false,
  }: {
    id: string;
    label: string;
    value: T | null;
    options: { value: T; label: string; note?: string; icon?: IconName }[];
    onchange: (value: T) => void;
    check?: boolean;
    error?: string | null;
    hint?: string;
    /** Icona sopra il testo. */
    stacked?: boolean;
  } = $props();

  /** L'etichetta e gli errori portano qui: sull'opzione scelta, o sulla prima. */
  const target = $derived(Math.max(0, options.findIndex((option) => option.value === value)));
</script>

<Field {id} {label} {check} {error} {hint} group>
  {#snippet children()}
    <div class={["options", { check, invalid: error, stacked }]}>
      {#each options as option, index (option.value)}
        <label class={{ selected: value === option.value }}>
          <input
            type="radio"
            id={index === target ? id : undefined}
            name={id}
            value={option.value}
            checked={value === option.value}
            onchange={() => onchange(option.value)}
          />
          {#if option.icon}<Icon name={option.icon} />{/if}
          <span>{option.label}</span>
          {#if option.note}<small>{option.note}</small>{/if}
        </label>
      {/each}
    </div>
  {/snippet}
</Field>

<style>
  .options {
    display: grid;
    grid-auto-columns: 1fr;
    grid-auto-flow: column;
    gap: 0.5rem;
  }

  label {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 48px;
    padding: 0.5rem;
    border: 1px solid var(--control);
    border-radius: var(--radius-small);
    background: var(--surface);
    font-weight: 600;
    line-height: 1.2;
    text-align: center;
    cursor: pointer;
  }

  .stacked label {
    gap: 0.375rem;
    min-height: 84px;
  }

  small {
    color: var(--muted);
    font-weight: 400;
  }

  input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }

  .check label {
    border-color: var(--warn-line);
    background: var(--warn-soft);
  }

  .invalid label {
    border-color: var(--bad);
  }

  label.selected {
    border-color: var(--brand);
    background: var(--brand);
    color: var(--on-brand);
  }

  label.selected small {
    color: inherit;
  }

  /* Scelto dalla lettura ma non sicuro: resta visibile che è da guardare. */
  .check label.selected {
    box-shadow: 0 0 0 3px var(--warn-line);
  }

  label:has(:focus-visible) {
    outline: 3px solid var(--brand);
    outline-offset: 2px;
  }
</style>
