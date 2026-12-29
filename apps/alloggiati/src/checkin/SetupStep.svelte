<script lang="ts">
  import Segmented from "../components/Segmented.svelte";
  import Notice from "../components/Notice.svelte";
  import Stepper from "../components/Stepper.svelte";
  import { app } from "../lib/app.svelte";
  import { addDays, formatDate } from "../lib/format";
  import { isBlank, type ArrivalKind } from "../lib/guests";
  import { ui } from "../lib/ui.svelte";
  import ApartmentSelect from "../views/ApartmentSelect.svelte";
  import { MAX_NIGHTS, type Checkin } from "./model.svelte";
  import StepLayout from "./StepLayout.svelte";

  let { model, onnext }: { model: Checkin; onnext: () => void } = $props();

  /** Oltre, conviene dividere l'arrivo. */
  const MAX_GUESTS = 50;
  const PEOPLE: Record<Exclude<ArrivalKind, "single">, string> = {
    family: "Persone in famiglia",
    group: "Persone nel gruppo",
  };

  let apartmentError = $state<string | null>(null);
  let kind = $state<ArrivalKind | null>(null);
  const account = $derived(app.accounts.find((a) => a.id === model.accountId) ?? null);
  const yesterday = $derived(addDays(app.today, -1));
  const expired = $derived(model.date !== app.today && model.date !== yesterday);
  const needsApartment = $derived(account?.kind === "apartments");

  /** Chiede conferma solo se si perdono dati già inseriti. */
  async function setCount(count: number): Promise<boolean> {
    const lost = model.guests.slice(count).filter((g) => !isBlank(g)).length;
    if (lost) {
      const sure = await ui.confirm({
        title: "Togliere gli ospiti già inseriti?",
        text: lost === 1 ? "I dati dell'ultimo ospite vanno persi." : `I dati degli ultimi ${lost} ospiti vanno persi.`,
        confirm: "Togli",
        danger: true,
      });
      if (!sure) return false;
    }
    model.setCount(count);
    return true;
  }

  async function setKind(next: ArrivalKind) {
    // Il pulsante segue subito il tocco; se poi si annulla torna com'era.
    kind = next;
    const count = next === "single" ? 1 : Math.max(2, model.guests.length);
    if (await setCount(count)) model.kind = next;
    kind = null;
  }

  function setAccount(id: number) {
    model.accountId = id;
    model.apartmentId = app.accounts.find((a) => a.id === id)?.defaultApartment ?? null;
    apartmentError = null;
    app.selectAccount(id);
  }

  function next() {
    if (needsApartment && model.apartmentId === null) {
      apartmentError = "Scegli l'appartamento";
      document.getElementById("apartment")?.focus();
      return;
    }
    // La fotocamera può far chiudere l'app: la bozza esiste già prima di aprirla.
    void model.save(true);
    onnext();
  }
</script>

<StepLayout>
  {#snippet children()}
    <h1 tabindex="-1">Nuovo arrivo</h1>

    {#if app.accounts.length > 1}
      <div class="field">
        <label class="label" for="account">Struttura</label>
        <select
          id="account"
          class="input"
          value={model.accountId}
          onchange={(e) => setAccount(Number(e.currentTarget.value))}
        >
          {#each app.accounts as option (option.id)}
            <option value={option.id}>{option.label}</option>
          {/each}
        </select>
      </div>
    {/if}

    {#if needsApartment}
      <ApartmentSelect
        id="apartment"
        label="Appartamento"
        accountId={model.accountId}
        value={model.apartmentId}
        error={apartmentError}
        onchange={(value) => {
          model.apartmentId = value;
          apartmentError = null;
        }}
      />
    {/if}

    <Segmented
      id="kind"
      label="Chi arriva?"
      value={kind ?? model.kind}
      stacked
      options={[
        { value: "single", label: "Ospite singolo", icon: "person" },
        { value: "family", label: "Famiglia", icon: "family" },
        { value: "group", label: "Gruppo", icon: "group" },
      ]}
      onchange={setKind}
    />

    {#if model.kind !== "single"}
      <Stepper
        id="count"
        label={PEOPLE[model.kind]}
        value={model.guests.length}
        min={2}
        max={MAX_GUESTS}
        unit={["persona", "persone"]}
        onchange={setCount}
      />
      <p class="small muted">
        Il documento serve solo {model.kind === "family" ? "al capofamiglia" : "al capogruppo"}.
      </p>
    {/if}

    <Segmented
      id="date"
      label="Data di arrivo"
      value={model.date === app.today ? "today" : model.date === yesterday ? "yesterday" : null}
      options={[
        { value: "today", label: "Oggi", note: formatDate(app.today) },
        { value: "yesterday", label: "Ieri", note: formatDate(yesterday) },
      ]}
      onchange={(value) => (model.date = value === "today" ? app.today : yesterday)}
    />
    {#if expired}
      <Notice tone="warn" title="La data salvata è il {formatDate(model.date)}">
        <p>Il portale accetta solo gli arrivi di oggi e di ieri.</p>
      </Notice>
    {/if}

    <Stepper
      id="nights"
      label="Notti"
      value={model.nights}
      min={1}
      max={MAX_NIGHTS}
      unit={["notte", "notti"]}
      onchange={(value) => (model.nights = value)}
    />
  {/snippet}
  {#snippet footer()}
    <button type="button" class="btn primary big" onclick={next}>Continua</button>
  {/snippet}
</StepLayout>
