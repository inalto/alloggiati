<script lang="ts">
  import type { PlaceCode } from "../lib/api";
  import { placeByCode, placeLabel } from "../lib/places";

  let { code }: { code: PlaceCode } = $props();
</script>

{#await placeByCode(code)}…{:then place}{place ? placeLabel(place) : `codice ${code}`}{:catch}{code}{/await}
