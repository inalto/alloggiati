<!-- I dati che partono con la schedina, da rileggere in un colpo d'occhio. -->
<script lang="ts">
  import { ITALY, type GuestInput } from "../lib/api";
  import PlaceName from "../components/PlaceName.svelte";
  import { app } from "../lib/app.svelte";
  import { formatDate } from "../lib/format";

  let { guest }: { guest: GuestInput } = $props();

  const docType = $derived(
    app.docTypes.find((d) => d.code === guest.document?.docType)?.description ?? guest.document?.docType,
  );
</script>

<dl>
  <div>
    <dt>Nascita</dt>
    <dd>
      {guest.birthDate ? formatDate(guest.birthDate) : "data mancante"},
      {#if guest.birthState === ITALY && guest.birthComune}<PlaceName
          code={guest.birthComune}
        />{:else if guest.birthState && guest.birthState !== ITALY}<PlaceName
          code={guest.birthState}
        />{:else}luogo mancante{/if}
    </dd>
  </div>
  <div>
    <dt>Sesso</dt>
    <dd>{guest.sex === "male" ? "Maschio" : guest.sex === "female" ? "Femmina" : "mancante"}</dd>
  </div>
  <div>
    <dt>Cittadinanza</dt>
    <dd>{#if guest.citizenship}<PlaceName code={guest.citizenship} />{:else}mancante{/if}</dd>
  </div>
  {#if guest.document}
    <div>
      <dt>Documento</dt>
      <dd>
        {docType || "tipo mancante"},
        {#if guest.document.number}<span class="number">{guest.document.number}</span>{:else}numero mancante{/if}
      </dd>
    </div>
    <div>
      <dt>Rilasciato da</dt>
      <dd>
        {#if guest.document.issuePlace}<PlaceName code={guest.document.issuePlace} />{:else}mancante{/if}
      </dd>
    </div>
  {/if}
</dl>

<style>
  dl {
    display: grid;
    gap: 0.375rem;
  }

  div {
    display: grid;
    grid-template-columns: 7rem minmax(0, 1fr);
    gap: 0.5rem;
  }

  dt {
    color: var(--muted);
    font-size: 0.9375rem;
  }

  dd {
    overflow-wrap: anywhere;
  }

  .number {
    font-variant-numeric: tabular-nums;
    text-transform: uppercase;
  }
</style>
