<script lang="ts">
  import { tick } from "svelte";
  import { toUiError, type SubmitMode, type UiError } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import Notice from "../components/Notice.svelte";
  import { app } from "../lib/app.svelte";
  import { addDays, capitalize, formatDate, formatDay, plural } from "../lib/format";
  import { FIELD_LABELS, guestName, issueText, typeLabel } from "../lib/guests";
  import { ui } from "../lib/ui.svelte";
  import GuestFacts from "../views/GuestFacts.svelte";
  import ReportRows from "../views/ReportRows.svelte";
  import type { Checkin } from "./model.svelte";
  import StepLayout from "./StepLayout.svelte";

  let {
    model,
    submitError,
    onsubmit,
    ondiscard,
    onsetup,
    onguest,
  }: {
    model: Checkin;
    submitError: UiError | null;
    onsubmit: (mode: SubmitMode) => Promise<void>;
    ondiscard: () => void;
    onsetup: () => void;
    onguest: (index: number) => void;
  } = $props();

  let checkError = $state<string | null>(null);
  let result: HTMLElement | undefined = $state();
  /** Da ospite singolo: serve sapere se si aggiunge un familiare o un altro del gruppo. */
  let asking = $state(false);
  let choices: HTMLElement | undefined = $state();

  /** Durante verifica e invio i dati non si toccano. */
  const locked = $derived(model.busy !== null);
  const headLabel = $derived(typeLabel(model.type(0)).toLowerCase());

  const count = $derived(model.guests.length);
  const expired = $derived(model.date !== app.today && model.date !== addDays(app.today, -1));
  const nameOf = (index: number) => {
    const guest = model.guests[index];
    return (guest && guestName(guest)) || `Ospite ${index + 1}`;
  };
  /** Un capo rimasto solo, per esempio dopo aver tolto i familiari. */
  const lonelyHead = $derived(model.kind !== "single" && count === 1);
  // La data fuori tempo ha già il suo avviso, una volta sola.
  const issues = $derived(
    model.issues.filter((i) => i.field !== "arrival" && !(lonelyHead && i.field === "guestType")),
  );
  /** Una riga per ospite: mancano spesso più campi insieme. Le notti stanno nel primo passo. */
  const problems = $derived.by(() => {
    const texts = new Map<number | null, string[]>();
    for (const issue of issues) {
      const index = issue.field === "nights" ? null : issue.index;
      const label = issue.field && FIELD_LABELS[issue.field].toLowerCase();
      const text = issueText(issue).toLowerCase();
      const line = !label ? text : text === "campo obbligatorio" ? label : `${label} (${text})`;
      const known = texts.get(index) ?? [];
      if (!known.includes(line)) texts.set(index, [...known, line]);
    }
    return [...texts].map(([index, lines]) => ({ index, text: lines.join(", ") }));
  });
  const account = $derived(app.accounts.find((a) => a.id === model.accountId));

  // Aprendo il riepilogo si vede subito che cosa manca.
  $effect(() => {
    void model.draft;
    const timer = setTimeout(() => {
      model.check().then(
        () => (checkError = null),
        (error: unknown) => (checkError = toUiError(error).message),
      );
    }, 0);
    return () => clearTimeout(timer);
  });

  const ready = $derived(!model.issues.length && !expired && !lonelyHead && model.firstUnchecked < 0);

  async function run(mode: SubmitMode) {
    if (!ready) {
      showResult();
      return;
    }
    if (mode === "testThenSend") {
      const sure = await ui.confirm({
        title: count === 1 ? "Inviare la schedina?" : `Inviare ${count} schedine?`,
        text: `Arrivo di ${formatDay(model.date, app.today)}, ${plural(model.nights, "notte", "notti")}${app.accounts.length > 1 && account ? `, ${account.label}` : ""}. Dopo l'invio alla Polizia di Stato non si può annullare.`,
        confirm: "Invia",
      });
      if (!sure) return;
    }
    await onsubmit(mode);
    showResult();
  }

  function showResult() {
    requestAnimationFrame(() => {
      result?.scrollIntoView({ block: "start" });
      result?.focus({ preventScroll: true });
    });
  }

  /** Apre un ospite per correggerlo: i campi vuoti sono già errori. */
  function fix(index: number) {
    const guest = model.guests[index];
    if (guest) model.tried.add(guest.key);
    onguest(index);
  }

  async function addGuest() {
    if (model.kind !== "single") {
      append(model.kind);
      return;
    }
    asking = true;
    await tick();
    choices?.querySelector("button")?.focus();
  }

  function append(kind: "family" | "group") {
    model.kind = kind;
    model.setCount(count + 1);
    onguest(count);
  }

  function makeHead(index: number) {
    const name = nameOf(index);
    model.makeHead(index);
    ui.toast(`${name}: ${headLabel}`);
  }

  async function remove(index: number) {
    const sure = await ui.confirm({
      title: `Togliere ${nameOf(index)}?`,
      text: `I suoi dati vengono cancellati da questo arrivo.${
        index === 0 ? ` ${nameOf(1)} diventa ${headLabel} e servirà il suo documento.` : ""
      }`,
      confirm: "Togli",
      danger: true,
    });
    if (sure && !locked) model.removeGuest(index);
  }
</script>

<StepLayout>
  {#snippet children()}
    <h1 tabindex="-1">Riepilogo</h1>

    <div class="result" bind:this={result} tabindex="-1" aria-label="Esito">
      {#if submitError && submitError.kind !== "validation"}
        <Notice tone="bad" title={submitError.message} live>
          <p>
            {submitError.kind === "store" || submitError.kind === "internal"
              ? "Prima di riprovare controlla lo stato di questo arrivo nella scheda Arrivi."
              : "Nulla è stato inviato: la bozza è salvata e puoi riprovare."}
          </p>
        </Notice>
      {/if}

      {#if model.report}
        {const report = $derived(model.report)}
        {#if report.allAccepted}
          <Notice tone="good" title="Verifica superata" live>
            <p>I dati sono corretti ma non ancora inviati. Premi Invia per registrarli.</p>
          </Notice>
        {:else}
          {const wrong = $derived(report.rows.filter((r) => !r.ok).length)}
          <Notice tone="bad" title="Nulla è stato registrato" live>
            <p>
              {report.error ??
                (wrong === 1
                  ? "Una schedina non va bene. Correggila e riprova."
                  : `${wrong} schedine non vanno bene. Correggile e riprova.`)}
            </p>
          </Notice>
        {/if}
        {#if report.rows.length}
          <ReportRows rows={report.rows} {nameOf} accepted="Dati corretti" onfix={locked ? undefined : fix} />
        {/if}
      {/if}

      {#if checkError}<Notice tone="bad" title={checkError} live />{/if}

      {#if expired}
        <Notice tone="bad" title="Data di arrivo fuori tempo">
          <p>Il portale accetta solo gli arrivi di oggi e di ieri, non del {formatDate(model.date)}.</p>
          <p>Se la data è giusta non cambiarla: contatta la Questura per comunicarlo in ritardo.</p>
          {#snippet actions()}
            <button type="button" class="btn" disabled={locked} onclick={onsetup}>
              La data è sbagliata: correggi
            </button>
          {/snippet}
        </Notice>
      {/if}

      {#if lonelyHead}
        <Notice tone="warn" title="{typeLabel(model.type(0))} senza altri ospiti">
          <p>Aggiungi gli altri oppure registralo come ospite singolo.</p>
          {#snippet actions()}
            <button type="button" class="btn" disabled={locked} onclick={() => (model.kind = "single")}>
              Ospite singolo
            </button>
          {/snippet}
        </Notice>
      {/if}

      {#if model.rolesChanged}
        <Notice title="Ruolo degli ospiti cambiato">
          <p>
            Chi era a capo di questi ospiti è già registrato. Ora {count === 1
              ? "l'ospite va inviato come ospite singolo"
              : `${nameOf(0)} fa da ${typeLabel(model.type(0)).toLowerCase()}`} e serve il suo documento.
          </p>
        </Notice>
      {/if}

      {#if problems.length}
        <Notice tone="warn" title="Dati da completare">
          <ul class="issues">
            {#each problems as problem (problem.index)}
              <li>
                <button
                  type="button"
                  disabled={locked}
                  onclick={() => (problem.index === null ? onsetup() : fix(problem.index))}
                >
                  {#if count > 1 && problem.index !== null}<strong>{nameOf(problem.index)}:</strong>{/if}
                  {problem.text}
                </button>
              </li>
            {/each}
          </ul>
        </Notice>
      {/if}

      {#if model.firstUnchecked >= 0}
        <Notice tone="warn" title="Dati letti dalla foto da controllare">
          <p>Confrontali con il documento prima di inviare.</p>
          {#snippet actions()}
            <button type="button" class="btn" disabled={locked} onclick={() => onguest(model.firstUnchecked)}>
              Controlla {nameOf(model.firstUnchecked)}
            </button>
          {/snippet}
        </Notice>
      {/if}
    </div>

    <button type="button" class="card setup" disabled={locked} onclick={onsetup}>
      <span>
        <strong>{capitalize(formatDay(model.date, app.today))}, {plural(model.nights, "notte", "notti")}</strong>
        <span class="small muted">
          {formatDate(model.date)}{app.accounts.length > 1 && account ? `, ${account.label}` : ""}
        </span>
        <span class="sr-only">Modifica data, notti e tipo di arrivo</span>
      </span>
      <Icon name="edit" size={20} />
    </button>

    {#each model.guests as guest, index (guest.key)}
      {const input = $derived(model.draft.guests[index])}
      <article class="card">
        <header>
          <div>
            <h2>{nameOf(index)}</h2>
            <p class="small muted">{typeLabel(model.type(index))}</p>
          </div>
          {#if count > 1}
            <button
              type="button"
              class="icon-btn"
              aria-label="Togli {nameOf(index)}"
              disabled={locked}
              onclick={() => remove(index)}><Icon name="trash" size={20} /></button
            >
          {/if}
          <button
            type="button"
            class="icon-btn"
            aria-label="Modifica {nameOf(index)}"
            disabled={locked}
            onclick={() => fix(index)}><Icon name="edit" size={20} /></button
          >
        </header>
        {#if input}<GuestFacts guest={input} />{/if}
        {#if index > 0}
          <button type="button" class="btn plain" disabled={locked} onclick={() => makeHead(index)}>
            Rendi {headLabel}<span class="sr-only"> {nameOf(index)}</span>
          </button>
        {/if}
      </article>
    {/each}

    {#if asking && model.kind === "single"}
      <section class="card" bind:this={choices} aria-labelledby="add-title">
        <h2 id="add-title">Sono una famiglia o un gruppo?</h2>
        <div class="actions">
          <button type="button" class="btn" disabled={locked} onclick={() => append("family")}>
            <Icon name="family" size={20} />Famiglia
          </button>
          <button type="button" class="btn" disabled={locked} onclick={() => append("group")}>
            <Icon name="group" size={20} />Gruppo
          </button>
          <button type="button" class="btn plain" onclick={() => (asking = false)}>Annulla</button>
        </div>
      </section>
    {:else}
      <button type="button" class="btn" disabled={locked} onclick={addGuest}>
        <Icon name="plus" size={20} />{model.kind === "single"
          ? "Aggiungi un'altra persona"
          : model.kind === "group"
            ? "Aggiungi una persona"
            : "Aggiungi un familiare"}
      </button>
    {/if}
    <button type="button" class="btn plain danger" disabled={locked} onclick={ondiscard}>
      <Icon name="trash" size={20} />Elimina questo arrivo
    </button>
  {/snippet}

  {#snippet footer()}
    {#if model.busy}
      <p class="busy" role="status">
        <span class="spinner"></span>
        {model.busy === "testOnly" ? "Verifica in corso…" : "Invio in corso: non chiudere l'app…"}
      </p>
    {:else}
      <p class="small muted explain">Invia controlla i dati e poi li registra. Verifica li controlla soltanto.</p>
      <div class="buttons">
        <button type="button" class="btn big" onclick={() => run("testOnly")}>Verifica</button>
        <button type="button" class="btn primary big" onclick={() => run("testThenSend")}>Invia</button>
      </div>
    {/if}
  {/snippet}
</StepLayout>

<style>
  .result {
    display: grid;
    gap: 0.75rem;
    scroll-margin-top: 4.5rem;
  }

  .result:focus {
    outline: none;
  }

  .result:not(:has(*)) {
    display: none;
  }

  .issues button {
    min-height: 44px;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .setup {
    grid-template-columns: 1fr auto;
    align-items: center;
    text-align: left;
  }

  .setup > span {
    display: grid;
  }

  .setup:hover {
    background: var(--sunken);
  }

  article header {
    display: flex;
    align-items: flex-start;
  }

  article header > div {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  article .icon-btn {
    margin: -0.5rem -0.5rem 0 0;
    color: var(--muted);
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1.6fr;
    gap: 0.625rem;
  }

  .explain {
    text-align: center;
  }

  .busy {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.75rem;
    min-height: 56px;
    font-weight: 600;
  }
</style>
