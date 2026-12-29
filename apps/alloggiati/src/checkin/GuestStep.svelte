<script lang="ts">
  import { tick, untrack } from "svelte";
  import { on } from "svelte/events";
  import { SvelteSet } from "svelte/reactivity";
  import { ITALY, toUiError, type GuestDraft, type GuestField, type UiError } from "../lib/api";
  import DateField from "../components/DateField.svelte";
  import Field from "../components/Field.svelte";
  import Notice from "../components/Notice.svelte";
  import PlacePicker from "../components/PlacePicker.svelte";
  import Segmented from "../components/Segmented.svelte";
  import TextField from "../components/TextField.svelte";
  import { app } from "../lib/app.svelte";
  import { formatDate } from "../lib/format";
  import {
    applyScan,
    FIELD_LABELS,
    isBlank,
    issueText,
    mergeScan,
    needsDocument,
    typeLabel,
    type EditGuest,
  } from "../lib/guests";
  import type { Checkin } from "./model.svelte";
  import ScanPanel from "./ScanPanel.svelte";
  import StepLayout from "./StepLayout.svelte";

  let {
    model,
    index,
    onnext,
    onreview,
  }: { model: Checkin; index: number; onnext: () => void; onreview: () => void } = $props();

  /** I più usati, in cima all'elenco dei documenti. */
  const COMMON = ["IDELE", "IDENT", "PASOR", "PATEN"];
  /** Nell'ordine in cui si vedono. */
  const FIELDS: GuestField[] = [
    "surname",
    "name",
    "sex",
    "birthDate",
    "birthState",
    "birthComune",
    "birthProvince",
    "citizenship",
    "documentType",
    "documentNumber",
    "documentIssuePlace",
  ];
  const FIELD_IDS: Partial<Record<GuestField, string>> = {
    surname: "surname",
    name: "name",
    sex: "sex",
    birthDate: "birth-date",
    citizenship: "citizenship",
    documentType: "doc-type",
    documentNumber: "doc-number",
    documentIssuePlace: "doc-place",
  };

  // `{#key}` in Checkin rifà il componente quando cambia ospite.
  // svelte-ignore state_referenced_locally
  const guest = model.guests[index] as EditGuest;
  let manual = $state(false);
  let scanned = $state(false);
  let refused = $state(false);
  let failure = $state.raw<UiError | null>(null);
  let form: HTMLElement | undefined = $state();

  const type = $derived(model.type(index));
  const withDocument = $derived(needsDocument(type));
  const checks = $derived(model.checksOf(index));
  const last = $derived(index + 1 === model.guests.length);
  const open = $derived(manual || scanned || !isBlank(guest));
  const expired = $derived(guest.documentExpiry !== null && guest.documentExpiry < model.date);
  const docTypes = $derived({
    common: app.docTypes.filter((d) => COMMON.includes(d.code)),
    others: app.docTypes.filter((d) => !COMMON.includes(d.code)),
  });
  const abroad = $derived(guest.born === "abroad");
  const photos = $derived(model.photos.get(guest.key) ?? []);
  /** In famiglia cognome e cittadinanza sono spesso gli stessi: si propongono. */
  const head = $derived(model.kind === "family" && index > 0 ? model.guests[0] : undefined);
  const states = $derived(
    [...new Set([head?.citizenship, abroad ? guest.birthState : null, ITALY])].filter((code) => !!code),
  ) as string[];

  /** Il controllo che si vede davvero per quel campo. */
  function idOf(field: GuestField): string | undefined {
    if (field === "birthState") return abroad ? "birth-state" : "born";
    if (field === "birthComune" || field === "birthProvince")
      return guest.born === "italy" ? "birth-comune" : idOf("birthState");
    return FIELD_IDS[field];
  }

  /** Controlli già passati sullo schermo da quando sono stati letti. */
  const seen = new SvelteSet<string>();
  const pending = $derived.by(() => {
    const found = new Map<string, string>();
    for (const field of FIELDS) {
      const id = idOf(field);
      if (id && !found.has(id) && checks.includes(field)) found.set(id, FIELD_LABELS[field]);
    }
    return [...found].map(([id, label]) => ({ id, label }));
  });
  const unseen = $derived(pending.filter(({ id }) => !seen.has(id)));

  const wrapper = (id: string) => document.getElementById(id)?.closest<HTMLElement>(".field");

  $effect(() => {
    if (!form || !unseen.length) return;
    const ids = new Map<Element, string>();
    for (const { id } of unseen) {
      const element = wrapper(id);
      if (element) ids.set(element, id);
      // Senza un controllo da mostrare non deve bloccare il pulsante.
      else untrack(() => seen.add(id));
    }
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const id = ids.get(entry.target);
          if (entry.isIntersecting && id) seen.add(id);
        }
      },
      // Sotto la barra in alto e i pulsanti in basso non si vede nulla.
      { rootMargin: "-64px 0px -112px 0px", threshold: 0.75 },
    );
    for (const element of ids.keys()) observer.observe(element);
    return () => observer.disconnect();
  });

  function show(id: string) {
    const element = wrapper(id);
    seen.add(id);
    element?.scrollIntoView({ block: "center" });
    // Sul telefono il focus nel campo aprirebbe la tastiera, che copre la foto.
    if (app.mobile && element) element.tabIndex = -1;
    (app.mobile ? element : document.getElementById(id))?.focus({ preventScroll: true });
  }

  /** Invio, e il tasto "avanti" della tastiera, passano al controllo successivo. */
  $effect(() => {
    if (!form) return;
    const root = form;
    return on(root, "keydown", (event) => {
      const target = event.target;
      if (event.key !== "Enter" || event.defaultPrevented || !(target instanceof HTMLInputElement)) return;
      if (target.getAttribute("aria-expanded") === "true") return;
      event.preventDefault();
      // Di ogni gruppo di opzioni conta solo quella con l'id.
      const controls = [...root.querySelectorAll<HTMLElement>("input, select")].filter((c) => c.id);
      const following = controls[controls.indexOf(target) + 1];
      if (following) following.focus();
      else target.blur();
    });
  });

  const checking = (field: GuestField) => checks.includes(field);
  function errorOf(...fields: GuestField[]): string | null {
    if (!model.tried.has(guest.key)) return null;
    const issue = model.issuesOf(index).find((i) => i.field !== null && fields.includes(i.field));
    return issue ? issueText(issue) : null;
  }

  function set<K extends keyof EditGuest>(key: K, value: EditGuest[K], field: GuestField) {
    guest[key] = value;
    model.touch(index, field);
  }

  function setBorn(born: "italy" | "abroad") {
    set("born", born, "birthState");
    if (born === "italy") guest.birthState = null;
    else set("birthComune", null, "birthComune");
  }

  async function scan(draft: GuestDraft, merge: boolean) {
    if (merge) mergeScan(guest, draft);
    else applyScan(guest, draft);
    seen.clear();
    model.issues = model.issues.filter((i) => i.index !== index);
    scanned = true;
    refused = false;
    await tick();
    form?.focus({ preventScroll: true });
    // In cima c'è anche la foto, da confrontare con i campi.
    scrollTo(0, 0);
  }

  async function startManual() {
    manual = true;
    await tick();
    document.getElementById("surname")?.focus();
  }

  async function next() {
    failure = null;
    model.tried.add(guest.key);
    try {
      await model.check();
    } catch (error) {
      failure = toUiError(error);
      return;
    }
    // Tipo, data e notti si correggono dal riepilogo.
    const wrong = model.issuesOf(index).filter((i) => i.field !== null && idOf(i.field));
    if (wrong.length) {
      refused = true;
      await tick();
      const field = wrong[0]?.field;
      const id = field && idOf(field);
      if (id) document.getElementById(id)?.focus();
      return;
    }
    // Premendo "Ho controllato" i dati letti dalla foto sono confermati.
    guest.toCheck = [];
    onnext();
  }

  /** I campi vuoti restano segnalati nel riepilogo. */
  function later() {
    if (last) onreview();
    else onnext();
  }
</script>

<StepLayout>
  {#snippet children()}
    <div>
      <h1 tabindex="-1">
        {model.guests.length === 1 ? "Ospite" : `Ospite ${index + 1} di ${model.guests.length}`}
      </h1>
      {#if model.kind !== "single"}<p class="muted">{typeLabel(type)}</p>{/if}
    </div>

    <ScanPanel
      compact={open}
      hint={withDocument
        ? undefined
        : "Facoltativo: serve solo a compilare nome e nascita, il documento non viene inviato"}
      {photos}
      beforeopen={() => void model.save(true)}
      onphotos={(taken) => model.photos.set(guest.key, taken)}
      onscan={scan}
      onmanual={startManual}
    />

    {#if open}
      <section class="form" bind:this={form} tabindex="-1" aria-label="Dati dell'ospite">
        {#if pending.length}
          <Notice
            tone="warn"
            title={pending.length === 1 ? "Un campo da controllare" : `${pending.length} campi da controllare`}
          >
            <p>Confrontali con il documento: la lettura non è sicura.</p>
            <div class="chips">
              {#each pending as { id, label } (id)}
                <button type="button" onclick={() => show(id)}>{label}</button>
              {/each}
            </div>
            {#each guest.warnings as warning (warning)}<p>{warning}</p>{/each}
          </Notice>
        {:else if scanned}
          <Notice tone="good" title="Documento letto">
            <p>Dai comunque un'occhiata ai dati.</p>
          </Notice>
        {/if}
        {#if expired && guest.documentExpiry}
          <Notice tone="warn" title="Documento scaduto il {formatDate(guest.documentExpiry)}" />
        {/if}

        <div class="card">
          <TextField
            id="surname"
            label="Cognome"
            value={guest.surname}
            oninput={(v) => set("surname", v, "surname")}
            check={checking("surname")}
            error={errorOf("surname")}
            maxlength={100}
            enterkeyhint="next"
            upper
          />
          {#if head?.surname.trim() && !guest.surname.trim()}
            {const surname = $derived(head.surname.trim())}
            <div class="chips">
              <button
                type="button"
                aria-label="Usa il cognome {surname}"
                onclick={() => {
                  set("surname", surname, "surname");
                  document.getElementById("name")?.focus();
                }}>{surname}</button
              >
            </div>
          {/if}
          <TextField
            id="name"
            label="Nome"
            value={guest.name}
            oninput={(v) => set("name", v, "name")}
            check={checking("name")}
            error={errorOf("name")}
            maxlength={100}
            enterkeyhint="next"
            upper
          />
          <Segmented
            id="sex"
            label="Sesso"
            value={guest.sex}
            options={[
              { value: "male", label: "Maschio" },
              { value: "female", label: "Femmina" },
            ]}
            onchange={(v) => set("sex", v, "sex")}
            check={checking("sex")}
            error={errorOf("sex")}
          />
          <DateField
            id="birth-date"
            label="Data di nascita"
            value={guest.birthDate}
            onchange={(v) => set("birthDate", v, "birthDate")}
            check={checking("birthDate")}
            error={errorOf("birthDate")}
          />
          <Segmented
            id="born"
            label="Nato in"
            value={guest.born}
            options={[
              { value: "italy", label: "Italia" },
              { value: "abroad", label: "Estero" },
            ]}
            onchange={setBorn}
            check={checking("birthState")}
            error={abroad ? null : errorOf("birthState")}
          />
          {#if guest.born === "italy"}
            <PlacePicker
              id="birth-comune"
              label="Comune di nascita"
              kind="comune"
              validOn={guest.birthDate}
              value={guest.birthComune}
              onchange={(v) => set("birthComune", v, "birthComune")}
              check={checking("birthComune")}
              error={errorOf("birthComune", "birthProvince")}
            />
          {:else if abroad}
            <PlacePicker
              id="birth-state"
              label="Stato di nascita"
              kind="state"
              excludeItaly
              value={guest.birthState}
              onchange={(v) => set("birthState", v, "birthState")}
              check={checking("birthState")}
              error={errorOf("birthState")}
            />
          {/if}
          <PlacePicker
            id="citizenship"
            label="Cittadinanza"
            kind="state"
            value={guest.citizenship}
            suggestions={states}
            onchange={(v) => set("citizenship", v, "citizenship")}
            check={checking("citizenship")}
            error={errorOf("citizenship")}
            placeholder="Scrivi lo stato"
          />
        </div>

        {#if withDocument}
          <h2>Documento</h2>
          <div class="card">
            <Field id="doc-type" label="Tipo" check={checking("documentType")} error={errorOf("documentType")}>
              {#snippet children({ describedby })}
                <select
                  id="doc-type"
                  class={["input", { check: checking("documentType"), invalid: errorOf("documentType") }]}
                  aria-describedby={describedby}
                  aria-invalid={errorOf("documentType") ? "true" : undefined}
                  value={guest.docType}
                  onchange={(e) => set("docType", e.currentTarget.value, "documentType")}
                >
                  <option value="">Scegli…</option>
                  <optgroup label="Più usati">
                    {#each docTypes.common as docType (docType.code)}
                      <option value={docType.code}>{docType.description}</option>
                    {/each}
                  </optgroup>
                  <optgroup label="Altri">
                    {#each docTypes.others as docType (docType.code)}
                      <option value={docType.code}>{docType.description}</option>
                    {/each}
                  </optgroup>
                </select>
              {/snippet}
            </Field>
            <TextField
              id="doc-number"
              label="Numero"
              value={guest.docNumber}
              oninput={(v) => set("docNumber", v, "documentNumber")}
              check={checking("documentNumber")}
              error={errorOf("documentNumber")}
              maxlength={40}
              enterkeyhint="next"
              upper
            />
            <PlacePicker
              id="doc-place"
              label="Rilasciato da"
              hint="Documento italiano: il comune. Documento estero: lo stato."
              value={guest.issuePlace}
              excludeItaly
              suggestions={guest.citizenship && guest.citizenship !== ITALY
                ? [guest.citizenship]
                : guest.born === "italy" && guest.birthComune
                  ? [guest.birthComune]
                  : []}
              onchange={(v) => set("issuePlace", v, "documentIssuePlace")}
              check={checking("documentIssuePlace")}
              error={errorOf("documentIssuePlace")}
              placeholder="Comune o stato"
            />
          </div>
        {/if}
      </section>
    {/if}
  {/snippet}

  {#snippet footer()}
    {#if failure}<p class="error-text" role="alert">{failure.message}</p>{/if}
    {#if refused && model.issuesOf(index).length}
      <p class="error-text" role="alert">Completa i campi in rosso.</p>
      <button type="button" class="btn plain" onclick={later}>Completa più tardi</button>
    {/if}
    {#if open}
      {const following = $derived(unseen[0])}
      <button
        type="button"
        class="btn primary big"
        onclick={() => (following ? show(following.id) : next())}
      >
        {following ? "Prossimo campo da controllare" : checks.length ? "Ho controllato, continua" : last ? "Vai al riepilogo" : "Prossimo ospite"}
      </button>
    {:else}
      <button type="button" class="btn plain" onclick={later}>
        {last ? "Salta e vai al riepilogo" : "Salta e passa al prossimo"}
      </button>
    {/if}
  {/snippet}
</StepLayout>

<style>
  .form {
    display: grid;
    gap: 1rem;
    scroll-margin-top: 4.5rem;
  }

  .form:focus {
    outline: none;
  }
</style>
