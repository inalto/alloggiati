<script lang="ts">
  import {
    deleteArrival,
    draftFromRejected,
    getArrival,
    listReceipts,
    openPortal,
    resolveUncertain,
    type ArrivalDetail,
    type Receipt,
  } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import Notice from "../components/Notice.svelte";
  import StatusBadge, { ARRIVAL_LOOK } from "../components/StatusBadge.svelte";
  import { app } from "../lib/app.svelte";
  import { addDays, capitalize, dateInRome, formatDate, formatDay, formatInstant, plural } from "../lib/format";
  import { typeLabel } from "../lib/guests";
  import { Loader } from "../lib/loader.svelte";
  import { nav } from "../lib/nav.svelte";
  import { ui } from "../lib/ui.svelte";
  import GuestFacts from "./GuestFacts.svelte";
  import OpenReceipt from "./OpenReceipt.svelte";
  import ReportRows from "./ReportRows.svelte";

  let { id }: { id: number } = $props();

  const loader = new Loader<{ arrival: ArrivalDetail; receipt: Receipt | null }>();
  let busy = $state(false);

  $effect(() => {
    void app.revision;
    const arrivalId = id;
    void loader.run(async () => {
      const arrival = await getArrival(arrivalId);
      const sentOn = arrival.sentAt && dateInRome(arrival.sentAt);
      const receipts = sentOn ? await listReceipts(arrival.accountId).catch(() => []) : [];
      return { arrival, receipt: receipts.find((r) => r.date === sentOn && r.available) ?? null };
    });
  });

  const arrival = $derived(loader.data?.arrival);
  const rejected = $derived(arrival?.report?.rows.filter((r) => !r.ok).length ?? 0);
  const sentToday = $derived(!!arrival?.sentAt && dateInRome(arrival.sentAt) === app.today);
  /** Il portale accetta solo gli arrivi di oggi e di ieri. */
  const late = $derived(!!arrival && arrival.arrivalDate < addDays(app.today, -1));
  const resubmission = $derived(arrival?.report?.resubmission ?? null);
  const nights = $derived(arrival?.guests[0]?.nights);

  function nameOf(index: number): string {
    const guest = arrival?.guests[index];
    return (guest && `${guest.surname} ${guest.name}`.trim()) || `Ospite ${index + 1}`;
  }

  async function run(action: () => Promise<void>) {
    busy = true;
    try {
      await action();
    } catch (error) {
      ui.fail(error);
    } finally {
      busy = false;
      app.changed();
    }
  }

  const fixRejected = () =>
    run(async () => {
      const draft = await draftFromRejected(id);
      nav.startCheckin(draft, { step: "review" });
    });

  async function remove() {
    const sure = await ui.confirm({
      title: "Eliminare questo arrivo?",
      text: "Sparisce dall'elenco. Non è mai stato inviato alla Polizia.",
      confirm: "Elimina",
      danger: true,
    });
    if (!sure) return;
    busy = true;
    try {
      await deleteArrival(id);
      ui.toast("Arrivo eliminato");
      app.changed();
      nav.back();
    } catch (error) {
      ui.fail(error);
    } finally {
      busy = false;
    }
  }

  async function portal() {
    try {
      await openPortal();
    } catch (error) {
      ui.fail(error);
    }
  }

  async function resolve(sent: boolean) {
    const sure = await ui.confirm(
      sent
        ? {
            title: "Le schedine risultano sul portale?",
            text: "L'arrivo sarà segnato come inviato e non si potrà più modificare.",
            confirm: "Sì, ci sono",
          }
        : {
            title: "Le schedine non risultano sul portale?",
            text: late
              ? "L'arrivo torna tra le bozze, ma il portale accetta solo arrivi di oggi e di ieri: contatta la Questura per comunicarlo in ritardo."
              : "L'arrivo torna tra le bozze e potrai inviarlo di nuovo. Se invece erano già registrate, finirebbero due volte.",
            confirm: "Non ci sono",
          },
    );
    if (!sure) return;
    await run(async () => {
      await resolveUncertain(id, sent);
      ui.toast(sent ? "Arrivo segnato come inviato" : "Arrivo riportato tra le bozze");
      if (!sent) nav.replace({ view: "checkin", id, session: Date.now(), step: "review" });
    });
  }
</script>

<div class="page">
  <header class="head">
    <button type="button" class="icon-btn" aria-label="Indietro" onclick={() => nav.back()}>
      <Icon name="back" />
    </button>
    <h1 tabindex="-1">
      Arrivo{arrival ? ` di ${formatDay(arrival.arrivalDate, app.today)}` : ""}
    </h1>
    {#if arrival}<StatusBadge look={ARRIVAL_LOOK[arrival.status]} />{/if}
  </header>

  {#if loader.error}
    <Notice tone="bad" title={loader.error.message} live>
      {#snippet actions()}
        <button class="btn" type="button" onclick={() => app.changed()}>Riprova</button>
      {/snippet}
    </Notice>
  {:else if !arrival}
    <p class="muted" role="status">Caricamento…</p>
  {:else}
    {#if arrival.status === "sent"}
      <Notice tone="good" title="Inviato" live>
        <p>
          {arrival.guestCount === 1 ? "La schedina è stata acquisita" : `Le ${arrival.guestCount} schedine sono state acquisite`}
          dal portale{arrival.sentAt ? `, ${formatInstant(arrival.sentAt, app.today)}` : ""}.
        </p>
        {#if !loader.data?.receipt}
          <p>La ricevuta sarà disponibile dal giorno dopo l'invio.</p>
        {/if}
      </Notice>
    {:else if arrival.status === "partiallySent" && arrival.anonymized}
      <Notice title="Alcune schedine erano state scartate">
        <p>Le altre sono registrate. I dati degli ospiti sono già stati cancellati.</p>
      </Notice>
    {:else if arrival.status === "partiallySent" && arrival.settled && resubmission !== null}
      <Notice tone="good" title="Scartate reinviate">
        <p>Le schedine scartate sono passate a un altro invio: trovi lì il loro esito.</p>
        {#snippet actions()}
          <button class="btn" type="button" onclick={() => nav.go({ view: "arrival", id: resubmission })}>
            Apri il nuovo invio
          </button>
        {/snippet}
      </Notice>
    {:else if arrival.status === "partiallySent"}
      <Notice
        tone="warn"
        title={rejected === 1 ? "Una schedina è stata scartata" : `${rejected} schedine sono state scartate`}
        live
      >
        <p>Le altre sono registrate e non vanno reinviate. Correggi e invia solo quelle scartate.</p>
        {#snippet actions()}
          <button class="btn primary" type="button" disabled={busy} onclick={fixRejected}>
            {resubmission === null ? "Correggi le scartate" : "Apri la bozza delle scartate"}
          </button>
        {/snippet}
      </Notice>
    {:else if arrival.status === "uncertain"}
      <Notice tone="bad" title="Non sappiamo se l'invio è riuscito" live>
        <p>
          Le schedine sono partite ma il portale non ha confermato. Potrebbero essere già registrate:
          per questo l'app non le invia di nuovo da sola.
        </p>
      </Notice>
      <section class="card" aria-labelledby="uncertain-title">
        <h2 id="uncertain-title">Cosa fare{sentToday ? ", entro oggi" : ""}</h2>
        <ol class="steps">
          <li>
            Entra nel portale Alloggiati Web dal browser.
            <button class="btn" type="button" onclick={portal}>Apri il portale</button>
          </li>
          {#if sentToday}
            <li>Apri “Analisi Invii”, che mostra solo gli invii della giornata.</li>
            <li>
              Cerca {arrival.guestCount === 1 ? "la schedina di" : `le ${arrival.guestCount} schedine, a partire da`}
              {nameOf(0)}{arrival.sentAt ? `, ${arrival.guestCount === 1 ? "inviata" : "inviate"} ${formatInstant(arrival.sentAt, app.today)}` : ""}.
            </li>
          {:else}
            <li>
              “Analisi Invii” mostra solo la giornata in corso. Apri invece la ricevuta{arrival.sentAt
                ? ` del ${formatDate(dateInRome(arrival.sentAt))}`
                : " del giorno dell'invio"}, {loader.data?.receipt
                ? "già scaricata qui."
                : "dal portale o dalla sezione Ricevute."}
              {#if loader.data?.receipt}
                <OpenReceipt receipt={loader.data.receipt} label="Apri la ricevuta" />
              {/if}
            </li>
            <li>
              Confronta il numero di schedine: questo arrivo ne ha {arrival.guestCount}, da sommare agli
              altri invii di quel giorno.
            </li>
          {/if}
        </ol>
        <h3>Ho controllato sul portale:</h3>
        <div class="choices">
          <button class="btn" type="button" disabled={busy} onclick={() => resolve(true)}>
            Le schedine ci sono
          </button>
          <button class="btn" type="button" disabled={busy} onclick={() => resolve(false)}>
            Le schedine non ci sono
          </button>
        </div>
      </section>
    {:else if arrival.anonymized}
      <Notice title="Mai inviato">
        <p>
          Questo arrivo non è stato inviato in tempo e i dati degli ospiti sono stati cancellati. Se non lo
          hai comunicato in altro modo, contatta la Questura.
        </p>
        {#snippet actions()}
          <button class="btn" type="button" disabled={busy} onclick={remove}>
            <Icon name="trash" size={20} />Elimina questo arrivo
          </button>
        {/snippet}
      </Notice>
    {:else}
      <Notice title={arrival.status === "failed" ? "Rifiutato: nulla è stato registrato" : "Bozza non ancora inviata"}>
        {#snippet actions()}
          <button
            class="btn primary"
            type="button"
            onclick={() => nav.startCheckin(id, { step: "review" })}>Riprendi</button
          >
        {/snippet}
      </Notice>
    {/if}

    {#if arrival.report?.error && arrival.status !== "uncertain"}
      <p class="error-text">{arrival.report.error}</p>
    {/if}

    {#if loader.data?.receipt && arrival.status !== "uncertain"}
      <OpenReceipt receipt={loader.data.receipt} label="Apri la ricevuta" />
    {/if}

    {#if arrival.report?.rows.length && arrival.report.stage === "send" && !arrival.anonymized}
      <section class="section" aria-labelledby="rows-title">
        <h2 id="rows-title">Esito</h2>
        <ReportRows rows={arrival.report.rows} {nameOf} accepted="Acquisita" />
      </section>
    {/if}

    <section class="section" aria-labelledby="guests-title">
      <h2 id="guests-title">
        {plural(arrival.guestCount, "ospite", "ospiti")}{nights ? `, ${plural(nights, "notte", "notti")}` : ""}
      </h2>
      {#if arrival.anonymized && arrival.sentAt}
        <p class="muted">
          I dati sono stati cancellati dopo la ricevuta, come prevede la legge. La ricevuta resta come
          prova dell'invio.
        </p>
      {/if}
      {#each arrival.guests as guest, index (index)}
        <article class="card">
          <div>
            <h3>{nameOf(index)}</h3>
            {#if guest.guestType}<p class="small muted">{typeLabel(guest.guestType)}</p>{/if}
          </div>
          <GuestFacts {guest} />
        </article>
      {/each}
      <p class="small muted">
        {capitalize(`arrivo del ${formatDate(arrival.arrivalDate)}`)}{app.accounts.length > 1
          ? `, ${app.accountLabel(arrival.accountId)}`
          : ""}
      </p>
    </section>
  {/if}
</div>

<style>
  .head {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-left: -0.75rem;
  }

  h1 {
    flex: 1;
  }

  h3 {
    font-size: 1rem;
  }

  .steps {
    display: grid;
    gap: 0.5rem;
    padding-left: 1.25rem;
    list-style: decimal;
  }

  .steps :global(.btn) {
    display: flex;
    margin-top: 0.5rem;
  }

  .choices {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(13rem, 1fr));
    gap: 0.625rem;
  }
</style>
