<!-- Sul computer apre il PDF nel programma predefinito, sul telefono lo mostra qui. -->
<script lang="ts">
  import { openReceipt, type Receipt } from "../lib/api";
  import PdfViewer from "../components/PdfViewer.svelte";
  import { app } from "../lib/app.svelte";
  import { formatDate } from "../lib/format";
  import { ui } from "../lib/ui.svelte";

  let { receipt, label = "Apri" }: { receipt: Receipt; label?: string } = $props();

  let viewing = $state(false);

  async function open() {
    if (app.mobile) {
      viewing = true;
      return;
    }
    try {
      await openReceipt(receipt.accountId, receipt.date);
    } catch (error) {
      ui.fail(error);
      app.changed();
    }
  }
</script>

<button
  type="button"
  class="btn"
  aria-label={label === "Apri" ? `Apri la ricevuta del ${formatDate(receipt.date)}` : undefined}
  onclick={open}>{label}</button
>
{#if viewing}
  <PdfViewer accountId={receipt.accountId} date={receipt.date} onclose={() => (viewing = false)} />
{/if}
