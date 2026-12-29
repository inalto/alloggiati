<script lang="ts" module>
  import type { ArrivalStatus, Receipt } from "../lib/api";

  type Look = { text: string; tone: "plain" | "good" | "warn" | "bad" };

  export const ARRIVAL_LOOK: Record<ArrivalStatus, Look> = {
    draft: { text: "Bozza", tone: "plain" },
    sent: { text: "Inviato", tone: "good" },
    partiallySent: { text: "Inviato in parte", tone: "warn" },
    uncertain: { text: "Incerto", tone: "bad" },
    failed: { text: "Rifiutato", tone: "bad" },
  };

  export function receiptLook(receipt: Receipt): Look {
    if (receipt.available) return { text: "Scaricata", tone: "good" };
    if (receipt.state === "noSubmissions") return { text: "Nessun invio", tone: "plain" };
    if (receipt.state === "error") return { text: "Non scaricata", tone: "bad" };
    return { text: "File mancante", tone: "warn" };
  }
</script>

<script lang="ts">
  let { look }: { look: Look } = $props();
</script>

<span class={look.tone}>{look.text}</span>

<style>
  span {
    flex: none;
    padding: 0.1875rem 0.625rem;
    border-radius: 1rem;
    background: var(--bg);
    font-size: 0.8125rem;
    font-weight: 600;
    white-space: nowrap;
  }

  .good {
    background: var(--good-soft);
    color: var(--good);
  }

  .warn {
    background: var(--warn-soft);
    color: var(--warn);
  }

  .bad {
    background: var(--bad-soft);
    color: var(--bad);
  }
</style>
