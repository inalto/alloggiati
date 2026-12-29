<script lang="ts">
  import Icon from "./Icon.svelte";

  let {
    id,
    label,
    value,
    min,
    max,
    unit,
    onchange,
  }: {
    id: string;
    label: string;
    value: number;
    min: number;
    max: number;
    unit: [one: string, many: string];
    onchange: (value: number) => void;
  } = $props();

  function set(next: number) {
    const clamped = Math.min(max, Math.max(min, Math.round(next)));
    if (Number.isFinite(clamped) && clamped !== value) onchange(clamped);
  }
</script>

<div class="field">
  <label class="label" for={id}>{label}</label>
  <div class="stepper">
    <button type="button" aria-label="Meno {unit[1]}" disabled={value <= min} onclick={() => set(value - 1)}>
      <Icon name="minus" />
    </button>
    <div class="value">
      <input
        {id}
        type="text"
        inputmode="numeric"
        autocomplete="off"
        {value}
        onfocus={(e) => e.currentTarget.select()}
        onchange={(e) => {
          set(parseInt(e.currentTarget.value, 10));
          e.currentTarget.value = String(value);
        }}
      />
      <span aria-hidden="true">{value === 1 ? unit[0] : unit[1]}</span>
    </div>
    <button type="button" aria-label="Più {unit[1]}" disabled={value >= max} onclick={() => set(value + 1)}>
      <Icon name="plus" />
    </button>
  </div>
</div>

<style>
  .stepper {
    display: grid;
    grid-template-columns: 56px 1fr 56px;
    align-items: stretch;
    overflow: hidden;
    border: 1px solid var(--control);
    border-radius: var(--radius-small);
    background: var(--surface);
  }

  button {
    display: grid;
    place-items: center;
    min-height: 54px;
    border: 0;
    background: var(--brand-soft);
    color: var(--brand);
  }

  button:disabled {
    opacity: 0.4;
  }

  button:focus-visible,
  input:focus-visible {
    outline-offset: -3px;
  }

  .value {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.375rem;
    font-size: 1.125rem;
    font-weight: 700;
  }

  input {
    width: 2.75rem;
    height: 100%;
    border: 0;
    background: transparent;
    font-weight: 700;
    text-align: right;
  }
</style>
