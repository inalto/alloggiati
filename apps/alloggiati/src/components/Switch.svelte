<script lang="ts">
  let {
    label,
    hint,
    checked,
    disabled = false,
    onchange,
  }: {
    label: string;
    hint?: string;
    checked: boolean;
    disabled?: boolean;
    /** Falso o un errore riportano l'interruttore com'era. */
    onchange: (checked: boolean) => Promise<boolean> | Promise<void>;
  } = $props();

  const id = $props.id();
  let busy = $state(false);

  async function change(input: HTMLInputElement) {
    busy = true;
    try {
      await onchange(input.checked);
    } finally {
      busy = false;
      input.checked = checked;
    }
  }
</script>

<label class={{ disabled }}>
  <span class="text">
    <span class="name">{label}</span>
    {#if hint}<span class="small muted" id="{id}-hint">{hint}</span>{/if}
  </span>
  <input
    type="checkbox"
    role="switch"
    {checked}
    disabled={disabled || busy}
    aria-describedby={hint ? `${id}-hint` : undefined}
    onchange={(e) => change(e.currentTarget)}
  />
</label>

<style>
  label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    min-height: 48px;
    cursor: pointer;
  }

  .disabled {
    cursor: default;
  }

  .disabled .name {
    color: var(--muted);
  }

  .text {
    display: grid;
    gap: 0.125rem;
  }

  .name {
    font-weight: 600;
  }

  input {
    position: relative;
    flex: none;
    appearance: none;
    width: 52px;
    height: 32px;
    margin: 0;
    border: 2px solid var(--control);
    border-radius: 16px;
    background: var(--sunken);
    cursor: inherit;
    transition: background-color 0.15s;
  }

  input::before {
    position: absolute;
    top: 4px;
    left: 4px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--control);
    content: "";
    transition: translate 0.15s;
  }

  input:checked {
    border-color: var(--brand);
    background: var(--brand);
  }

  input:checked::before {
    background: var(--on-brand);
    translate: 20px;
  }
</style>
