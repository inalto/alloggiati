<script lang="ts">
  import { listReceipts, openReceiptsDir, type Receipt } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import Notice from "../components/Notice.svelte";
  import StatusBadge, { receiptLook } from "../components/StatusBadge.svelte";
  import { app } from "../lib/app.svelte";
  import { capitalize, formatDate, formatDay, formatMonth } from "../lib/format";
  import { Loader } from "../lib/loader.svelte";
  import { ui } from "../lib/ui.svelte";
  import AccountSwitcher from "./AccountSwitcher.svelte";
  import OpenReceipt from "./OpenReceipt.svelte";
  import SyncCard from "./SyncCard.svelte";

  const receipts = new Loader<Receipt[]>();

  $effect(() => {
    void app.revision;
    const accountId = app.account?.id;
    if (accountId !== undefined) void receipts.run(() => listReceipts(accountId));
  });

  const months = $derived.by(() => {
    const groups = new Map<string, Receipt[]>();
    for (const receipt of receipts.data ?? []) {
      const month = receipt.date.slice(0, 7);
      groups.set(month, [...(groups.get(month) ?? []), receipt]);
    }
    return [...groups.values()];
  });

  const note = (receipt: Receipt) =>
    receipt.state === "error"
      ? "Si riprova alla prossima sincronizzazione"
      : receipt.state === "downloaded" && !receipt.available
        ? "Il PDF è stato spostato o cancellato"
        : null;

  const openFolder = () => openReceiptsDir().catch((error: unknown) => ui.fail(error));
</script>

<div class="page">
  <header class="page-head">
    <h1 tabindex="-1">Ricevute</h1>
    <AccountSwitcher />
  </header>

  {#if app.account}<SyncCard accountId={app.account.id} />{/if}

  <p class="muted">
    La ricevuta è pronta dal giorno dopo l'invio e il portale la conserva per 30 giorni.
  </p>

  {#if !app.mobile}
    <div class="actions">
      <button type="button" class="btn" onclick={openFolder}>
        <Icon name="folder" size={20} />Apri la cartella
      </button>
    </div>
  {/if}

  {#if receipts.error}
    <Notice tone="bad" title={receipts.error.message} live>
      {#snippet actions()}
        <button class="btn" type="button" onclick={() => app.changed()}>Riprova</button>
      {/snippet}
    </Notice>
  {:else if months.length}
    {#each months as group (group[0]?.date.slice(0, 7))}
      <section class="section">
        <h2>{formatMonth(group[0]?.date ?? app.today)}</h2>
        <ul class="rows">
          {#each group as receipt (receipt.date)}
            <li class="row">
              <span class="row-main">
                <span class="row-title">{capitalize(formatDay(receipt.date, app.today))}</span>
                <span class="small muted">{note(receipt) ?? formatDate(receipt.date)}</span>
              </span>
              <StatusBadge look={receiptLook(receipt)} />
              {#if receipt.available}<OpenReceipt {receipt} />{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  {:else if receipts.data}
    <p class="muted">Ancora nessuna ricevuta: sincronizza per scaricare quelle degli ultimi 30 giorni.</p>
  {:else}
    <p class="muted" role="status">Caricamento…</p>
  {/if}
</div>
