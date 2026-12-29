<script lang="ts">
  import { listApartments, refreshApartments, toUiError, type Apartment } from "../lib/api";
  import Field from "../components/Field.svelte";
  import Icon from "../components/Icon.svelte";
  import { Loader } from "../lib/loader.svelte";

  let {
    id,
    label,
    accountId,
    value,
    onchange,
    none = "Scegli…",
    error = null,
  }: {
    id: string;
    label: string;
    accountId: number;
    /** 0 è un appartamento valido. */
    value: number | null;
    onchange: (value: number | null) => void;
    none?: string;
    error?: string | null;
  } = $props();

  const apartments = new Loader<Apartment[]>();
  let refreshing = $state(false);
  let failure = $state<string | null>(null);

  $effect(() => {
    const account = accountId;
    void apartments.run(() => listApartments(account));
  });

  async function refresh() {
    refreshing = true;
    failure = null;
    try {
      const list = await refreshApartments(accountId);
      await apartments.run(() => Promise.resolve(list));
    } catch (e) {
      failure = toUiError(e).message;
    } finally {
      refreshing = false;
    }
  }

  const list = $derived(apartments.data ?? []);
</script>

<Field {id} {label} error={error ?? failure ?? apartments.error?.message}>
  {#snippet children({ describedby })}
    {#if list.length}
      <select
        {id}
        class={["input", { invalid: error }]}
        aria-describedby={describedby}
        value={value === null ? "" : String(value)}
        onchange={(e) => onchange(e.currentTarget.value === "" ? null : Number(e.currentTarget.value))}
      >
        <option value="">{none}</option>
        {#each list as apartment (apartment.id)}
          <option value={String(apartment.id)}>{apartment.description}, {apartment.comune}</option>
        {/each}
        {#if value !== null && !list.some((a) => a.id === value)}
          <option value={String(value)}>Appartamento {value} (non più in elenco)</option>
        {/if}
      </select>
    {:else if apartments.data}
      <p class="muted">Nessun appartamento in elenco.</p>
    {/if}
    <button {...list.length ? {} : { id }} type="button" class="btn plain" disabled={refreshing} onclick={refresh}>
      {#if refreshing}<span class="spinner"></span>{:else}<Icon name="sync" size={20} />{/if}
      Aggiorna l'elenco dal portale
    </button>
  {/snippet}
</Field>

<style>
  .btn {
    justify-self: start;
  }
</style>
