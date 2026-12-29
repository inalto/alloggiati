<script lang="ts">
  import type { FullAutoFill, HTMLInputAttributes } from "svelte/elements";
  import Field from "./Field.svelte";

  let {
    id,
    label,
    value,
    oninput,
    onchange,
    check = false,
    error = null,
    hint,
    upper = false,
    secret = false,
    inputmode,
    placeholder,
    maxlength,
    enterkeyhint,
    autocomplete = "off",
  }: {
    id: string;
    label: string;
    value: string;
    oninput?: (value: string) => void;
    /** A modifica conclusa. */
    onchange?: (value: string) => void;
    check?: boolean;
    error?: string | null;
    hint?: string;
    /** Tastiera e testo in maiuscolo, come sui documenti. */
    upper?: boolean;
    secret?: boolean;
    inputmode?: HTMLInputAttributes["inputmode"];
    placeholder?: string;
    maxlength?: number;
    enterkeyhint?: HTMLInputAttributes["enterkeyhint"];
    autocomplete?: FullAutoFill;
  } = $props();

  let shown = $state(false);
</script>

<Field {id} {label} {check} {error} {hint}>
  {#snippet children({ describedby })}
    <div class="wrap">
      <input
        {id}
        class={["input", { check, invalid: error, upper, secret }]}
        type={secret && !shown ? "password" : "text"}
        {value}
        {inputmode}
        {placeholder}
        {maxlength}
        {enterkeyhint}
        {autocomplete}
        autocapitalize={upper ? "characters" : "off"}
        autocorrect="off"
        spellcheck="false"
        aria-invalid={error ? "true" : undefined}
        aria-describedby={describedby}
        oninput={(e) => oninput?.(e.currentTarget.value)}
        onchange={(e) => onchange?.(e.currentTarget.value)}
      />
      {#if secret}
        <button
          type="button"
          class="show"
          aria-pressed={shown}
          aria-label="Mostra {label}"
          onclick={() => (shown = !shown)}>{shown ? "Nascondi" : "Mostra"}</button
        >
      {/if}
    </div>
  {/snippet}
</Field>

<style>
  .wrap {
    position: relative;
  }

  .upper {
    text-transform: uppercase;
  }

  .upper::placeholder {
    text-transform: none;
  }

  .secret {
    padding-right: 6.25rem;
  }

  .show {
    position: absolute;
    inset: 2px 2px 2px auto;
    min-width: 5.75rem;
    border: 0;
    border-radius: var(--radius-small);
    background: transparent;
    color: var(--brand);
    font-size: 0.9375rem;
    font-weight: 600;
  }
</style>
