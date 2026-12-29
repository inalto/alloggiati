<!-- Compare solo con più di un account. -->
<script lang="ts">
  import { app } from "../lib/app.svelte";
</script>

{#if app.accounts.length > 1}
  <label>
    <span class="sr-only">Account</span>
    <select
      class="input"
      value={app.account?.id}
      onchange={(e) => app.selectAccount(Number(e.currentTarget.value))}
    >
      {#each app.accounts as account (account.id)}
        <option value={account.id}>{account.label}</option>
      {/each}
    </select>
  </label>
{/if}

<style>
  label {
    flex: 1 1 9rem;
    max-width: 15rem;
  }

  select {
    font-weight: 600;
    text-overflow: ellipsis;
  }
</style>
