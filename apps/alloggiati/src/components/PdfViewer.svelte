<!-- La WebView di Android non mostra i PDF: si disegnano qui, senza file temporanei. -->
<script lang="ts">
  import { readReceipt, toUiError, type IsoDate } from "../lib/api";
  import { formatDate } from "../lib/format";
  import Icon from "./Icon.svelte";

  let {
    accountId,
    date,
    onclose,
  }: { accountId: number; date: IsoDate; onclose: () => void } = $props();

  const MAX_SCALE = 3;
  let dialog: HTMLDialogElement | undefined = $state();
  let pages: HTMLDivElement | undefined = $state();
  let loading = $state(true);
  let error = $state<string | null>(null);
  let zoomed = $state(false);

  $effect(() => {
    dialog?.showModal();
  });

  $effect(() => {
    const target = pages;
    if (!target) return;
    let gone = false;
    let release: (() => void) | undefined;
    (async () => {
      const [pdfjs, worker] = await Promise.all([
        import("pdfjs-dist/legacy/build/pdf.mjs"),
        import("pdfjs-dist/legacy/build/pdf.worker.min.mjs?url"),
      ]);
      pdfjs.GlobalWorkerOptions.workerSrc = worker.default;
      const data = new Uint8Array(await readReceipt(accountId, date));
      const task = pdfjs.getDocument({ data });
      release = () => void task.destroy();
      if (gone) return release();
      const pdf = await task.promise;
      const width = target.clientWidth;
      for (let number = 1; number <= pdf.numPages && !gone; number++) {
        const page = await pdf.getPage(number);
        const fit = width / page.getViewport({ scale: 1 }).width;
        const viewport = page.getViewport({ scale: fit * Math.min(MAX_SCALE, devicePixelRatio * 2) });
        const canvas = document.createElement("canvas");
        canvas.width = viewport.width;
        canvas.height = viewport.height;
        canvas.setAttribute("role", "img");
        canvas.setAttribute("aria-label", `Pagina ${number} di ${pdf.numPages}`);
        await page.render({ canvas, viewport }).promise;
        if (!gone) target.append(canvas);
        loading = false;
      }
    })().catch((e: unknown) => {
      if (gone) return;
      const failure = toUiError(e);
      error = failure.kind === "internal" ? "PDF non leggibile" : failure.message;
      loading = false;
    });
    return () => {
      gone = true;
      release?.();
    };
  });
</script>

<dialog bind:this={dialog} aria-labelledby="pdf-title" {onclose}>
  <header>
    <h2 id="pdf-title">Ricevuta del {formatDate(date)}</h2>
    <button type="button" class="btn plain" aria-pressed={zoomed} onclick={() => (zoomed = !zoomed)}>
      {zoomed ? "Riduci" : "Ingrandisci"}
    </button>
    <button type="button" class="icon-btn" aria-label="Chiudi" onclick={() => dialog?.close()}>
      <Icon name="close" />
    </button>
  </header>
  <div class="scroll">
    {#if loading}<p role="status">Apertura del PDF…</p>{/if}
    {#if error}<p class="error-text" role="alert">{error}</p>{/if}
    <div class={["pages", { zoomed }]} bind:this={pages}></div>
  </div>
</dialog>

<style>
  dialog {
    width: 100vw;
    max-width: none;
    height: 100dvh;
    max-height: none;
    padding: var(--safe-top) 0 0;
    border: 0;
    background: var(--bg);
    color: var(--text);
  }

  dialog[open] {
    display: grid;
    grid-template-rows: auto 1fr;
  }

  header {
    display: flex;
    align-items: center;
    padding: 0.25rem 0.25rem 0.25rem 1rem;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
  }

  h2 {
    flex: 1;
  }

  .scroll {
    overflow: auto;
    padding: 0.75rem 0.75rem calc(0.75rem + var(--safe-bottom));
  }

  .pages {
    display: grid;
    gap: 0.75rem;
    max-width: 60rem;
    margin: 0 auto;
  }

  .zoomed {
    width: 200%;
    max-width: none;
  }

  .pages :global(canvas) {
    width: 100%;
    background: #fff;
    box-shadow: var(--shadow);
  }
</style>
