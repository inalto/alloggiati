<!-- Procedura di arrivo: dati generali, un ospite per volta, riepilogo e invio. -->
<script lang="ts">
  import { tick, untrack } from "svelte";
  import { deleteArrival, getArrival, toUiError, type SubmitMode, type UiError } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import Notice from "../components/Notice.svelte";
  import { app } from "../lib/app.svelte";
  import { nav, type CheckinStep, type Route } from "../lib/nav.svelte";
  import { ui } from "../lib/ui.svelte";
  import GuestStep from "./GuestStep.svelte";
  import { Checkin } from "./model.svelte";
  import ReviewStep from "./ReviewStep.svelte";
  import SetupStep from "./SetupStep.svelte";

  let { route }: { route: Extract<Route, { view: "checkin" }> } = $props();

  /** Da qui si torna uscendo: i passi intermedi non restano nella cronologia. */
  const entry = nav.position;
  let model = $state.raw<Checkin | null>(null);
  let failure = $state.raw<UiError | null>(null);
  let submitError = $state.raw<UiError | null>(null);
  let wizard: HTMLElement | undefined = $state();

  async function load(id: number) {
    failure = null;
    try {
      const loaded = await Checkin.load(id);
      if (loaded) model = loaded;
      else nav.replace({ view: "arrival", id });
    } catch (error) {
      failure = toUiError(error);
    }
    // Il titolo compare solo adesso: `App` non ha trovato dove portare il focus.
    await tick();
    wizard?.querySelector<HTMLElement>("h1")?.focus({ preventScroll: true });
  }

  untrack(() => {
    if (route.id === null) model = Checkin.create();
    else void load(route.id);
  });

  $effect(() => model?.watch());

  $effect(() => {
    const flush = () => {
      if (document.visibilityState === "hidden") void model?.save();
    };
    document.addEventListener("visibilitychange", flush);
    return () => {
      document.removeEventListener("visibilitychange", flush);
      nav.locked = false;
      void model?.close().then(() => app.changed());
    };
  });

  // Se la pagina si ricarica, la cronologia deve ritrovare la bozza.
  $effect(() => {
    const id = model?.id ?? null;
    if (id !== null && route.id !== id) untrack(() => nav.replace({ ...route, id }));
  });

  const count = $derived(model?.guests.length ?? 1);
  const index = $derived(route.step === "guest" ? Math.min(route.index, count - 1) : 0);
  const position = $derived(route.step === "setup" ? 1 : route.step === "guest" ? index + 2 : count + 2);

  function go(step: CheckinStep) {
    if (nav.locked) return;
    submitError = null;
    nav.go({ view: "checkin", id: model?.id ?? null, session: route.session, ...step });
  }

  async function submit(mode: SubmitMode) {
    if (!model || model.busy) return;
    submitError = null;
    nav.locked = true;
    let sent = false;
    try {
      const report = await model.submit(mode);
      sent = report.status !== "draft" && report.status !== "failed";
    } catch (error) {
      submitError = toUiError(error);
      sent = await sentAnyway(model.id);
    } finally {
      nav.locked = false;
    }
    if (sent && model.id !== null) {
      model.seal();
      app.changed();
      nav.finish(entry, { view: "arrival", id: model.id });
    }
  }

  /** Dopo un errore decide lo stato registrato: un invio partito non si ripropone. */
  async function sentAnyway(id: number | null): Promise<boolean> {
    if (id === null) return false;
    try {
      const { status } = await getArrival(id);
      return status !== "draft" && status !== "failed";
    } catch {
      return false;
    }
  }

  const confirmDiscard = () =>
    ui.confirm({
      title: "Eliminare questo arrivo?",
      text: "I dati inseriti vengono cancellati. Nulla è stato inviato alla Polizia.",
      confirm: "Elimina",
      danger: true,
    });

  /** I dati salvati non si leggono: resta solo da toglierlo dall'elenco. */
  async function discardUnreadable(id: number) {
    if (!(await confirmDiscard())) return;
    try {
      await deleteArrival(id);
      ui.toast("Arrivo eliminato");
      app.changed();
      nav.leave(entry);
    } catch (error) {
      ui.fail(error);
    }
  }

  async function discard() {
    if (!model || model.busy || !(await confirmDiscard()) || model.busy) return;
    try {
      await model.discard();
      ui.toast("Arrivo eliminato");
      nav.leave(entry);
    } catch (error) {
      ui.fail(error);
    }
  }
</script>

<div class="wizard" bind:this={wizard}>
  <header>
    <button
      type="button"
      class="icon-btn"
      aria-label="Indietro"
      disabled={nav.locked}
      onclick={() => nav.back()}
    >
      <Icon name="back" />
    </button>
    <div class="progress">
      <p class="small muted">
        Passo {position} di {count + 2}
        {#if model?.saveState === "saving"}<span>Salvataggio…</span>
        {:else if model?.saveState === "saved"}<span>Bozza salvata</span>{/if}
      </p>
      <progress max={count + 2} value={position} aria-hidden="true"></progress>
    </div>
    <button
      type="button"
      class="icon-btn"
      aria-label="Chiudi e tieni la bozza"
      disabled={nav.locked}
      onclick={() => nav.leave(entry)}
    >
      <Icon name="close" />
    </button>
  </header>

  {#if model?.saveState === "error" && !model.busy}
    <div class="save-error">
      <Notice tone="bad" title="Bozza non salvata" live>
        <p>{model.saveError?.message}</p>
        {#snippet actions()}
          <button type="button" class="btn" onclick={() => model?.save()}>Riprova</button>
        {/snippet}
      </Notice>
    </div>
  {/if}

  {#if failure}
    <div class="page">
      <h1 tabindex="-1">Arrivo non disponibile</h1>
      <Notice tone="bad" title={failure.message} live />
      <button type="button" class="btn" onclick={() => nav.leave(entry)}>Torna indietro</button>
      {#if failure.kind === "invalid" && route.id !== null}
        {const id = $derived(route.id)}
        <button type="button" class="btn plain danger" onclick={() => discardUnreadable(id)}>
          <Icon name="trash" size={20} />Elimina questo arrivo
        </button>
      {/if}
    </div>
  {:else if !model}
    <p class="page muted" role="status">Caricamento…</p>
  {:else if route.step === "setup"}
    <SetupStep {model} onnext={() => go({ step: "guest", index: 0 })} />
  {:else if route.step === "guest"}
    {#key model.guests[index]?.key}
      <GuestStep
        {model}
        {index}
        onnext={() => go(index + 1 < count ? { step: "guest", index: index + 1 } : { step: "review" })}
        onreview={() => go({ step: "review" })}
      />
    {/key}
  {:else}
    <ReviewStep
      {model}
      {submitError}
      onsubmit={submit}
      ondiscard={discard}
      onsetup={() => go({ step: "setup" })}
      onguest={(i) => go({ step: "guest", index: i })}
    />
  {/if}
</div>

<style>
  .wizard {
    display: flex;
    flex-direction: column;
    min-height: calc(100dvh - var(--safe-top));
  }

  header {
    position: sticky;
    z-index: 5;
    top: 0;
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: calc(0.25rem + var(--safe-top)) 0.25rem 0.25rem;
    margin-top: calc(-1 * var(--safe-top));
    background: var(--bg);
  }

  .progress {
    display: grid;
    flex: 1;
    gap: 0.25rem;
  }

  .progress p {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0 0.5rem;
  }

  .save-error {
    padding: 0.5rem 1rem 0;
  }

  @media (min-width: 900px) {
    /* Stessa colonna della pagina sotto, che accanto al menu laterale parte da sinistra. */
    header {
      width: 100%;
      max-width: 48rem;
      padding-inline: 1.5rem;
    }
  }
</style>
