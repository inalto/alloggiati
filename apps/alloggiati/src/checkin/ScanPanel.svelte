<!-- Foto del documento: scelta, lettura, errori e anteprima. Le foto restano in memoria. -->
<script lang="ts">
  import { onDestroy } from "svelte";
  import {
    discardCaptures,
    preparePhoto,
    scanDocument,
    toUiError,
    type GuestDraft,
    type UiError,
  } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import ModelsDownload from "../components/ModelsDownload.svelte";
  import Notice from "../components/Notice.svelte";
  import { app } from "../lib/app.svelte";
  import { nothingRead } from "../lib/guests";
  import { isPlainHttp, remoteHost } from "../lib/ollama";

  let {
    compact,
    hint,
    photos,
    beforeopen,
    onphotos,
    onscan,
    onmanual,
  }: {
    /** Ci sono già dei dati: la foto non è più l'azione principale. */
    compact: boolean;
    hint?: string;
    /** Lati già fotografati: li tiene chi chiama, così restano cambiando schermata. */
    photos: Blob[];
    beforeopen: () => void;
    onphotos: (photos: Blob[]) => void;
    /** `merge`: è l'altro lato dello stesso documento. */
    onscan: (draft: GuestDraft, merge: boolean) => void;
    onmanual: () => void;
  } = $props();

  const SLOW_MS = 12_000;

  let camera: HTMLInputElement | undefined = $state();
  let gallery: HTMLInputElement | undefined = $state();
  let previews = $state.raw<string[]>([]);
  let enlarged = $state<number | null>(null);
  let reading = $state(false);
  let slow = $state(false);
  /** Foto elaborata, ma senza trovarci dati. */
  let unread = $state(false);
  let error = $state.raw<UiError | null>(null);
  let current = $state.raw<Blob | null>(null);
  let merge = false;
  let source: "camera" | "gallery" = "camera";
  let attempt = 0;
  let destroyed = false;
  onDestroy(() => (destroyed = true));

  $effect(() => {
    const urls = photos.map((photo) => URL.createObjectURL(photo));
    previews = urls;
    return () => urls.forEach((url) => URL.revokeObjectURL(url));
  });

  const enabled = $derived(app.settings?.ocrEnabled || app.settings?.ollamaEnabled);
  const host = $derived(
    app.settings?.ollamaEnabled ? remoteHost(app.settings.ollamaUrl) : null,
  );
  /** Errori da cui si esce solo con un'altra foto. */
  const newPhoto = $derived(unread || error?.kind === "image");
  const retryable = $derived(
    error !== null && ["io", "ocr", "internal", "busy", "store"].includes(error.kind),
  );

  function pick(from: "camera" | "gallery", other = false) {
    source = from;
    merge = other;
    beforeopen();
    (from === "camera" && app.mobile ? camera : gallery)?.click();
  }

  /** Android lascia lo scatto su disco: si elimina appena non serve più. */
  const cleanUp = () => void discardCaptures().catch(() => undefined);

  async function picked(input: HTMLInputElement) {
    const file = input.files?.[0];
    if (!file) return;
    const turn = ++attempt;
    reading = true;
    slow = false;
    unread = false;
    error = null;
    enlarged = null;
    let photo: Blob;
    try {
      photo = await preparePhoto(file);
    } catch (e) {
      if (turn === attempt) {
        error = toUiError(e);
        reading = false;
      }
      return;
    } finally {
      // Così la stessa foto si può scegliere di nuovo.
      input.value = "";
      cleanUp();
    }
    if (destroyed || turn !== attempt) return;
    current = photo;
    onphotos(merge ? [...photos, photo] : [photo]);
    await read();
  }

  async function read() {
    if (destroyed || !current) return;
    const turn = ++attempt;
    reading = true;
    slow = false;
    unread = false;
    error = null;
    const timer = setTimeout(() => (slow = true), SLOW_MS);
    try {
      const draft = await scanDocument(current);
      if (destroyed || turn !== attempt) return;
      // I dati di prima restano: una foto illeggibile non deve cancellarli.
      if (nothingRead(draft)) unread = true;
      else onscan(draft, merge);
    } catch (e) {
      if (turn === attempt) error = toUiError(e);
    } finally {
      clearTimeout(timer);
      if (turn === attempt) reading = false;
    }
  }

  /** La lettura in corso finisce da sola: il suo risultato viene ignorato. */
  function cancel() {
    attempt++;
    reading = false;
    onmanual();
  }
</script>

<input
  bind:this={camera}
  class="sr-only"
  type="file"
  accept="image/*"
  capture="environment"
  tabindex="-1"
  aria-hidden="true"
  data-testid="camera"
  onchange={(e) => picked(e.currentTarget)}
  oncancel={cleanUp}
/>
<input
  bind:this={gallery}
  class="sr-only"
  type="file"
  accept="image/*"
  tabindex="-1"
  aria-hidden="true"
  data-testid="gallery"
  onchange={(e) => picked(e.currentTarget)}
  oncancel={cleanUp}
/>

{#snippet destination()}
  {#if host}
    <p class="small muted">
      La foto sarà inviata a {host}{isPlainHttp(app.settings?.ollamaUrl ?? "") ? ", senza cifratura" : ""}.
    </p>
  {/if}
{/snippet}

{#if reading}
  {const preview = $derived(previews.at(-1))}
  <div class="card reading">
    {#if preview}<img src={preview} alt="" />{/if}
    <p class="status" role="status">
      <span class="spinner"></span>{slow ? "Ci vuole più del solito…" : "Lettura del documento…"}
    </p>
    <button type="button" class="btn plain" onclick={cancel}>Annulla e compila a mano</button>
  </div>
{:else}
  {#if error?.kind === "modelsMissing"}
    <Notice title="Prima lettura: servono i modelli" live>
      <p>Riconoscono il testo su questo dispositivo. Si scaricano una volta sola, poi la foto viene letta.</p>
      <ModelsDownload ondone={read} />
    </Notice>
  {:else if error || unread}
    <Notice tone="warn" title="Documento non letto" live>
      {#if unread}
        <p>Prova con più luce, il documento intero e senza riflessi, oppure compila a mano.</p>
      {:else if retryable}
        <p>La lettura non è partita. Riprova o compila a mano.</p>
      {:else}
        <p>{error?.message}</p>
      {/if}
      {#snippet actions()}
        {#if newPhoto}
          <button type="button" class="btn" onclick={() => pick(source, merge)}>
            {app.mobile ? "Rifai la foto" : "Cambia foto"}
          </button>
        {:else if retryable && current}
          <button type="button" class="btn" onclick={read}>Riprova con questa foto</button>
        {/if}
      {/snippet}
    </Notice>
  {/if}

  {#if error?.kind === "modelsMissing" && !compact}
    <!-- La foto c'è già: resta solo da decidere se scaricare. -->
    <button type="button" class="btn plain" onclick={onmanual}>
      <Icon name="edit" size={20} />Compila a mano
    </button>
  {:else if !enabled}
    {#if !compact}
      <Notice title="Lettura dei documenti disattivata">
        <p>Puoi attivarla nelle impostazioni. Intanto compila i campi a mano.</p>
      </Notice>
      <button type="button" class="btn primary big" onclick={onmanual}>Compila a mano</button>
    {/if}
  {:else if compact}
    <div class="again">
      {#each previews as preview, index (preview)}
        <button
          type="button"
          class={["thumb", { enlarged: enlarged === index }]}
          aria-expanded={enlarged === index}
          aria-label="{enlarged === index ? 'Riduci' : 'Ingrandisci'} la foto{previews.length > 1
            ? ` ${index + 1}`
            : ''}"
          onclick={() => (enlarged = enlarged === index ? null : index)}
          ><img src={preview} alt="Documento fotografato" /></button
        >
      {/each}
      <div class="actions">
        {#if photos.length}
          <button type="button" class="btn" onclick={() => pick(source, true)}>
            <Icon name="plus" size={20} />{app.mobile ? "Fotografa l'altro lato" : "Aggiungi l'altro lato"}
          </button>
        {/if}
        {#if app.mobile}
          <button type="button" class="btn" onclick={() => pick("camera")}>
            <Icon name="camera" size={20} />{photos.length ? "Rifai la foto" : "Scansiona documento"}
          </button>
          <button type="button" class="btn plain" onclick={() => pick("gallery")}>Dalla galleria</button>
        {:else}
          <button type="button" class="btn" onclick={() => pick("gallery")}>
            <Icon name="image" size={20} />{photos.length ? "Cambia foto" : "Scegli la foto del documento"}
          </button>
        {/if}
      </div>
    </div>
    {#if photos.length}
      <p class="small muted">
        L'altro lato completa i dati già letti. Una nuova foto, invece, li sostituisce.
      </p>
    {/if}
    {@render destination()}
  {:else}
    <div class="start">
      <button type="button" class="scan" onclick={() => pick(app.mobile ? "camera" : "gallery")}>
        <Icon name={app.mobile ? "camera" : "image"} size={44} />
        <strong>{app.mobile ? "Scansiona documento" : "Scegli la foto del documento"}</strong>
        <span>{hint ?? "Inquadra il lato con le righe di lettere e simboli <<<"}</span>
      </button>
      {@render destination()}
      {#if app.mobile}
        <button type="button" class="btn" onclick={() => pick("gallery")}>
          <Icon name="image" size={20} />Scegli dalla galleria
        </button>
      {/if}
      <button type="button" class="btn plain" onclick={onmanual}>
        <Icon name="edit" size={20} />Compila a mano
      </button>
    </div>
  {/if}
{/if}

<style>
  .start {
    display: grid;
    gap: 0.625rem;
  }

  .scan {
    display: grid;
    gap: 0.5rem;
    justify-items: center;
    padding: 2.25rem 1.25rem;
    border: 0;
    border-radius: 20px;
    background: var(--brand);
    color: var(--on-brand);
    text-align: center;
  }

  .scan:hover {
    background: var(--brand-strong);
  }

  .scan strong {
    font-size: 1.25rem;
  }

  .reading {
    justify-items: center;
    text-align: center;
  }

  .status {
    display: flex;
    gap: 0.75rem;
    align-items: center;
    font-weight: 600;
  }

  .status .spinner {
    color: var(--brand);
  }

  .reading img {
    max-width: 100%;
    max-height: 30dvh;
    border-radius: var(--radius-small);
  }

  .again {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.75rem;
  }

  .thumb {
    width: 88px;
    height: 60px;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--control);
    border-radius: var(--radius-small);
    background: var(--sunken);
  }

  .thumb img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .thumb.enlarged {
    flex-basis: 100%;
    width: 100%;
    height: auto;
  }

  .thumb.enlarged img {
    height: auto;
  }
</style>
