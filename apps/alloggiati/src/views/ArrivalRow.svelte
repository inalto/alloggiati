<script lang="ts">
  import type { ArrivalSummary } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import StatusBadge, { ARRIVAL_LOOK } from "../components/StatusBadge.svelte";
  import { app } from "../lib/app.svelte";
  import { addDays, formatDate, formatDay } from "../lib/format";
  import { nav } from "../lib/nav.svelte";

  let { arrival }: { arrival: ArrivalSummary } = $props();

  /** Come `UNSENT_DAYS` in `alloggiati-app`. */
  const UNSENT_DAYS = 7;

  const editable = $derived(
    (arrival.status === "draft" || arrival.status === "failed") && !arrival.anonymized,
  );
  const yesterday = $derived(addDays(app.today, -1));
  const others = $derived(arrival.guestCount - 1);
  const title = $derived.by(() => {
    if (arrival.anonymized) return "Dati degli ospiti cancellati";
    const first = arrival.firstGuest ?? "Senza nome";
    return others > 0 ? `${first} e ${others === 1 ? "un altro" : `altri ${others}`}` : first;
  });

  function open() {
    if (editable) nav.startCheckin(arrival.id, { step: "review" });
    else nav.go({ view: "arrival", id: arrival.id });
  }
</script>

<button type="button" class="row" disabled={nav.locked} onclick={open}>
  <span class="row-main">
    <span class={["row-title", { muted: arrival.anonymized }]}>{title}</span>
    <span class="small muted">Arrivo: {formatDay(arrival.arrivalDate, app.today)}</span>
    {#if editable && arrival.arrivalDate === yesterday}
      <span class="small late">Da inviare entro oggi</span>
    {:else if editable && arrival.arrivalDate < yesterday}
      <span class="small late">
        Fuori tempo: contatta la Questura.{app.settings?.purgeAfterReceipt
          ? ` I dati saranno cancellati dopo il ${formatDate(addDays(arrival.arrivalDate, UNSENT_DAYS))}.`
          : ""}
      </span>
    {/if}
  </span>
  <StatusBadge look={ARRIVAL_LOOK[arrival.status]} />
  <Icon name="next" size={20} />
</button>

<style>
  .late {
    color: var(--warn);
    font-weight: 600;
  }
</style>
