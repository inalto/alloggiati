<!-- Ricerca di un comune o di uno stato (combobox ARIA con elenco in linea). -->
<script lang="ts">
  import { ITALY, searchPlaces, toUiError, type IsoDate, type Place, type PlaceCode, type PlaceKind } from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { plural } from "../lib/format";
  import { placeByCode, placeLabel, placeNote, rememberPlace } from "../lib/places";
  import Field from "./Field.svelte";
  import Icon from "./Icon.svelte";

  let {
    id,
    label,
    value,
    onchange,
    kind,
    validOn = null,
    excludeItaly = false,
    suggestions = [],
    check = false,
    error = null,
    hint,
    placeholder = "Scrivi le prime lettere",
  }: {
    id: string;
    label: string;
    value: PlaceCode | null;
    onchange: (value: PlaceCode | null) => void;
    kind?: PlaceKind;
    /** Preferisce i luoghi esistenti a questa data. */
    validOn?: IsoDate | null;
    /** Per il rilascio in Italia serve il comune. */
    excludeItaly?: boolean;
    /** Scelte rapide a campo vuoto. */
    suggestions?: PlaceCode[];
    check?: boolean;
    error?: string | null;
    hint?: string;
    placeholder?: string;
  } = $props();

  const DELAY_MS = 120;

  /** Testo in corso di ricerca; `null` quando si mostra il luogo scelto. */
  let query = $state<string | null>(null);
  let chosen = $state.raw<Place | null>(null);
  let results = $state.raw<Place[]>([]);
  let searched = $state<string | null>(null);
  let failed = $state<string | null>(null);
  let active = $state(0);
  let focused = $state(false);
  let input: HTMLInputElement | undefined = $state();
  let list: HTMLUListElement | undefined = $state();

  $effect(() => {
    const code = value;
    if (code === null) {
      chosen = null;
      return;
    }
    // Arrivato da fuori, per esempio da una foto: vale più del testo in corso.
    query = null;
    placeByCode(code).then(
      (place) => {
        if (value === code) chosen = place;
      },
      () => undefined,
    );
  });

  $effect(() => {
    const text = query?.trim() ?? "";
    const options = { kind, validOn, limit: 20 };
    if (!text) {
      results = [];
      searched = null;
      return;
    }
    const timer = setTimeout(async () => {
      try {
        const found = await searchPlaces(text, options);
        if (query?.trim() !== text) return;
        results = excludeItaly ? found.filter((p) => p.code !== ITALY) : found;
        failed = null;
      } catch (e) {
        results = [];
        failed = toUiError(e).message;
      }
      searched = text;
      active = 0;
    }, DELAY_MS);
    return () => clearTimeout(timer);
  });

  const open = $derived(query !== null && query.trim() !== "" && searched !== null);
  const shown = $derived(query ?? (chosen ? placeLabel(chosen) : ""));

  const found = $derived(
    !open
      ? ""
      : results.length
        ? plural(results.length, "risultato", "risultati")
        : (failed ?? "Nessun risultato: controlla come è scritto"),
  );

  // Sul telefono la tastiera lascia poco spazio: il campo sale in cima, l'elenco sotto.
  $effect(() => {
    if (open && app.mobile) input?.closest(".field")?.scrollIntoView({ block: "start" });
  });

  $effect(() => {
    if (open) list?.children[active]?.scrollIntoView({ block: "nearest" });
  });

  function choose(place: Place) {
    rememberPlace(place);
    chosen = place;
    query = null;
    onchange(place.code);
  }

  function type(text: string) {
    query = text;
    // Un testo diverso dal luogo scelto non deve lasciare il codice di prima.
    if (value !== null) onchange(null);
  }

  function clear() {
    query = null;
    onchange(null);
    input?.focus();
  }

  function leave() {
    focused = false;
    // Il nome scritto per intero e senza omonimi vale come scelta.
    const text = query?.trim().toUpperCase();
    const exact = text && searched?.toUpperCase() === text ? results.filter((p) => p.name === text) : [];
    if (exact.length === 1 && exact[0]) choose(exact[0]);
    else if (!text) query = null;
  }

  function key(event: KeyboardEvent) {
    const current = results[active];
    if (!open || !current) return;
    if (event.key === "ArrowDown") active = (active + 1) % results.length;
    else if (event.key === "ArrowUp") active = (active - 1 + results.length) % results.length;
    else if (event.key === "Enter") choose(current);
    else if (event.key === "Escape") query = null;
    else return;
    event.preventDefault();
  }

  const problem = $derived(
    !focused && query?.trim() && value === null ? "Scegli una voce dall'elenco" : error,
  );
</script>

<Field {id} {label} {check} error={problem} {hint}>
  {#snippet children({ describedby })}
    <div class="wrap">
      <input
        bind:this={input}
        {id}
        class={["input", { check, invalid: problem }]}
        type="text"
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={open}
        aria-controls={open ? `${id}-list` : undefined}
        aria-activedescendant={open && results.length ? `${id}-${active}` : undefined}
        aria-invalid={problem ? "true" : undefined}
        aria-describedby={describedby}
        autocomplete="off"
        autocapitalize="characters"
        autocorrect="off"
        spellcheck="false"
        enterkeyhint="next"
        {placeholder}
        value={shown}
        oninput={(e) => type(e.currentTarget.value)}
        onkeydown={key}
        onblur={leave}
        onfocus={(e) => {
          focused = true;
          e.currentTarget.select();
        }}
      />
      {#if shown}
        <button type="button" class="clear" aria-label="Svuota {label}" onclick={clear}>
          <Icon name="close" size={20} />
        </button>
      {/if}
    </div>
    <!-- Sempre presente: una regione creata già piena spesso non viene letta. -->
    <p class="sr-only" role="status">{found}</p>
    {#if chosen?.endValidity && query === null}
      <p class="small muted">{placeNote(chosen)}</p>
    {/if}
    {#if open}
      <div class="results">
        <ul bind:this={list} id="{id}-list" role="listbox" aria-label={label}>
          {#each results as place, index (place.code)}
            <!-- Da tastiera si sceglie con le frecce e Invio nel campo. -->
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <li
              id="{id}-{index}"
              role="option"
              aria-selected={index === active}
              onpointerdown={(e) => e.preventDefault()}
              onclick={() => choose(place)}
            >
              <span>{placeLabel(place)}</span>
              <small class={{ ended: place.endValidity }}>{placeNote(place)}</small>
            </li>
          {/each}
        </ul>
        {#if !results.length}
          <p class="none">{found}</p>
        {/if}
      </div>
    {:else if !shown && suggestions.length}
      <div class="chips">
        {#each suggestions as code (code)}
          {#await placeByCode(code) then place}
            {#if place}
              <button type="button" onclick={() => choose(place)}>{placeLabel(place)}</button>
            {/if}
          {:catch}{""}{/await}
        {/each}
      </div>
    {/if}
  {/snippet}
</Field>

<style>
  .wrap {
    position: relative;
  }

  .input {
    padding-right: 3rem;
    text-transform: uppercase;
  }

  .input::placeholder {
    text-transform: none;
  }

  .clear {
    position: absolute;
    top: 0;
    right: 0;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border: 0;
    border-radius: var(--radius-small);
    background: transparent;
    color: var(--muted);
  }

  .results {
    border: 1px solid var(--control);
    border-radius: var(--radius-small);
    background: var(--surface);
  }

  ul {
    max-height: min(15.5rem, 40dvh);
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0 0.75rem;
    min-height: 48px;
    padding: 0.5rem 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }

  li + li {
    border-top: 1px solid var(--line);
  }

  li[aria-selected="true"] {
    background: var(--brand-soft);
  }

  small {
    color: var(--muted);
    font-size: 0.8125rem;
    font-weight: 400;
  }

  .ended {
    color: var(--warn);
    font-weight: 600;
  }

  .none {
    padding: 0.75rem;
  }
</style>
