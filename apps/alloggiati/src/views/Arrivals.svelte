<script lang="ts">
  import { listArrivals, type ArrivalStatus, type ArrivalSummary } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import Notice from "../components/Notice.svelte";
  import Segmented from "../components/Segmented.svelte";
  import { app } from "../lib/app.svelte";
  import { Loader } from "../lib/loader.svelte";
  import { nav } from "../lib/nav.svelte";
  import AccountSwitcher from "./AccountSwitcher.svelte";
  import ArrivalRow from "./ArrivalRow.svelte";

  type Filter = "all" | "open" | "sent";
  const STATUSES: Record<Filter, ArrivalStatus[]> = {
    all: [],
    open: ["draft", "failed", "uncertain", "partiallySent"],
    sent: ["sent", "partiallySent"],
  };
  const EMPTY: Record<Filter, string> = {
    all: "Qui compariranno gli arrivi registrati.",
    open: "Niente in sospeso.",
    sent: "Nessun arrivo inviato.",
  };
  const PAGE = 50;

  let filter = $state<Filter>("all");
  let limit = $state(PAGE);
  const arrivals = new Loader<ArrivalSummary[]>();

  $effect(() => {
    void app.revision;
    const accountId = app.account?.id;
    // Uno in più per sapere se ce ne sono altri.
    const request = { accountId, statuses: STATUSES[filter], limit: limit + 1 };
    const open = filter === "open";
    void arrivals.run(() => listArrivals(request, open));
  });
</script>

<div class="page">
  <header class="page-head">
    <h1 tabindex="-1">Arrivi</h1>
    <AccountSwitcher />
  </header>

  <Segmented
    id="arrivals-filter"
    label="Mostra"
    value={filter}
    options={[
      { value: "all", label: "Tutti" },
      { value: "open", label: "In sospeso" },
      { value: "sent", label: "Inviati" },
    ]}
    onchange={(value) => {
      filter = value;
      limit = PAGE;
    }}
  />

  {#if arrivals.error}
    <Notice tone="bad" title={arrivals.error.message} live>
      {#snippet actions()}
        <button class="btn" type="button" onclick={() => app.changed()}>Riprova</button>
      {/snippet}
    </Notice>
  {:else if arrivals.data?.length}
    <ul class="rows" aria-busy={arrivals.loading}>
      {#each arrivals.data.slice(0, limit) as arrival (arrival.id)}
        <li><ArrivalRow {arrival} /></li>
      {/each}
    </ul>
    {#if arrivals.data.length > limit}
      <button type="button" class="btn" onclick={() => (limit += PAGE)}>Mostra altri</button>
    {/if}
  {:else if arrivals.data}
    <p class="muted">{EMPTY[filter]}</p>
  {:else}
    <p class="muted" role="status">Caricamento…</p>
  {/if}

  <button type="button" class="btn primary" onclick={() => nav.startCheckin()}>
    <Icon name="plus" size={20} />Nuovo arrivo
  </button>
</div>
