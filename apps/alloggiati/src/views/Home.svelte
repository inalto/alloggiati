<script lang="ts">
  import {
    listArrivals,
    listReminders,
    type ArrivalSummary,
    type Reminder,
  } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import Notice from "../components/Notice.svelte";
  import UpdateActions from "../components/UpdateActions.svelte";
  import { app } from "../lib/app.svelte";
  import { Loader } from "../lib/loader.svelte";
  import { nav } from "../lib/nav.svelte";
  import { updates } from "../lib/updates.svelte";
  import AccountSwitcher from "./AccountSwitcher.svelte";
  import ArrivalRow from "./ArrivalRow.svelte";
  import SyncCard from "./SyncCard.svelte";

  const MAX_DRAFTS = 5;
  const todo = new Loader<{ drafts: ArrivalSummary[]; reminders: Reminder[] }>();

  $effect(() => {
    void app.revision;
    const accountId = app.account?.id;
    if (accountId === undefined) return;
    void todo.run(async () => {
      const [drafts, reminders] = await Promise.all([
        listArrivals({ accountId, statuses: ["draft", "failed"], limit: MAX_DRAFTS + 1 }, true),
        listReminders(),
      ]);
      return {
        drafts,
        // Le bozze di questo account sono già nell'elenco qui sotto.
        reminders: reminders.filter((r) => r.kind !== "draftNotSent" || r.accountId !== accountId),
      };
    });
  });

  let heading: HTMLElement | undefined = $state();

  /** L'avviso sparisce con il pulsante che aveva il focus. */
  function postpone() {
    updates.postpone();
    heading?.focus();
  }

  function open(reminder: Reminder) {
    app.selectAccount(reminder.accountId);
    if (reminder.arrivalId === null) nav.tab({ view: "receipts" });
    else if (reminder.kind === "draftNotSent") nav.startCheckin(reminder.arrivalId, { step: "review" });
    else nav.go({ view: "arrival", id: reminder.arrivalId });
  }
</script>

<div class="page">
  <header class="page-head">
    <h1 bind:this={heading} tabindex="-1">{app.accounts.length > 1 ? "Alloggiati" : (app.account?.label ?? "Alloggiati")}</h1>
    <AccountSwitcher />
  </header>

  <button type="button" class="new" disabled={nav.locked} onclick={() => nav.startCheckin()}>
    <span class="plus"><Icon name="plus" size={32} /></span>
    <span>
      <strong>Nuovo arrivo</strong>
      <small>Fotografa il documento e invia</small>
    </span>
  </button>

  {#if !app.mobile}
    {const news = $derived(updates.inHome && updates.info ? `È disponibile la versione ${updates.info.version}` : "")}
    <p class="sr-only" role="status">{news}</p>
    {#if news}
      <Notice title={news}>
        <UpdateActions onlater={postpone} />
      </Notice>
    {/if}
  {/if}

  {#if todo.error}
    <Notice tone="bad" title={todo.error.message} live>
      {#snippet actions()}
        <button class="btn" type="button" onclick={() => app.changed()}>Riprova</button>
      {/snippet}
    </Notice>
  {/if}

  {#if todo.data?.reminders.length}
    <section class="section" aria-labelledby="todo-title">
      <h2 id="todo-title">Da sistemare</h2>
      <ul class="rows">
        {#each todo.data.reminders as reminder (reminder.key)}
          <li>
            <button type="button" class="row" disabled={nav.locked} onclick={() => open(reminder)}>
              <span class="alert"><Icon name="alert" /></span>
              <span class="row-main">
                <span>{reminder.message}</span>
                {#if app.accounts.length > 1}
                  <span class="small muted">{app.accountLabel(reminder.accountId)}</span>
                {/if}
              </span>
              <Icon name="next" size={20} />
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  <section class="section" aria-labelledby="drafts-title">
    <h2 id="drafts-title">Arrivi da inviare</h2>
    {#if todo.data?.drafts.length}
      <ul class="rows">
        {#each todo.data.drafts.slice(0, MAX_DRAFTS) as arrival (arrival.id)}
          <li><ArrivalRow {arrival} /></li>
        {/each}
      </ul>
      {#if todo.data.drafts.length > MAX_DRAFTS}
        <button
          type="button"
          class="btn plain"
          disabled={nav.locked}
          onclick={() => nav.tab({ view: "arrivals" })}
        >
          Vedi tutti
        </button>
      {/if}
    {:else if todo.data}
      <p class="muted">Nessuna bozza in sospeso.</p>
    {:else if todo.loading}
      <p class="muted">Caricamento…</p>
    {/if}
  </section>

  {#if app.account}
    <section class="section" aria-labelledby="sync-title">
      <h2 id="sync-title">Ricevute</h2>
      <SyncCard accountId={app.account.id} />
    </section>
  {/if}
</div>

<style>
  .new {
    display: flex;
    align-items: center;
    gap: 1rem;
    width: 100%;
    min-height: 112px;
    padding: 1.25rem;
    border: 0;
    border-radius: 20px;
    background: var(--brand);
    color: var(--on-brand);
    text-align: left;
    box-shadow: var(--shadow);
  }

  .new:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .new:hover:not(:disabled) {
    background: var(--brand-strong);
  }

  .new strong {
    display: block;
    font-size: 1.375rem;
    line-height: 1.2;
  }

  .new small {
    font-size: 1rem;
  }

  .plus {
    display: grid;
    place-items: center;
    flex: none;
    width: 60px;
    height: 60px;
    border: 2px solid currentcolor;
    border-radius: 50%;
  }

  .alert {
    display: flex;
    color: var(--warn);
  }
</style>
