<!-- Una data lontana si scrive prima di quanto si trovi in un calendario. -->
<script lang="ts">
  import type { IsoDate } from "../lib/api";
  import { formatDate, maskDate, parseDate } from "../lib/format";
  import Field from "./Field.svelte";

  let {
    id,
    label,
    value,
    onchange,
    check = false,
    error = null,
  }: {
    id: string;
    label: string;
    value: IsoDate | null;
    onchange: (value: IsoDate | null) => void;
    check?: boolean;
    error?: string | null;
  } = $props();

  // Il testo incompleto vive qui; vince il valore esterno quando cambia, come dopo una foto.
  let typed = $state<{ text: string; value: IsoDate | null } | null>(null);
  const text = $derived(typed && typed.value === value ? typed.text : value ? formatDate(value) : "");
  const incomplete = $derived(text !== "" && value === null);
  let touched = $state(false);
  const problem = $derived(
    incomplete && (touched || error || text.length === 10)
      ? "Data non valida: scrivila come 31/12/1980"
      : error,
  );

  function input(event: Event & { currentTarget: HTMLInputElement }) {
    const field = event.currentTarget;
    const atEnd = field.selectionStart === field.value.length;
    const digits = field.value.slice(0, field.selectionStart ?? 0).replace(/\D/g, "").length;
    const masked = maskDate(field.value);
    const parsed = parseDate(masked);
    typed = { text: masked, value: parsed };
    field.value = masked;
    if (!atEnd) {
      const position = digits + (digits > 2 ? 1 : 0) + (digits > 4 ? 1 : 0);
      field.setSelectionRange(position, position);
    }
    onchange(parsed);
  }
</script>

<Field {id} {label} {check} error={problem}>
  {#snippet children({ describedby })}
    <input
      {id}
      class={["input", { check, invalid: problem }]}
      type="text"
      inputmode="numeric"
      placeholder="gg/mm/aaaa"
      autocomplete="off"
      enterkeyhint="next"
      value={text}
      aria-invalid={problem ? "true" : undefined}
      aria-describedby={describedby}
      oninput={input}
      onfocus={() => (touched = false)}
      onblur={() => (touched = true)}
    />
  {/snippet}
</Field>
