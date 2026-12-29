<script lang="ts">
  import { deleteAccount } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import { app } from "../lib/app.svelte";
  import { nav } from "../lib/nav.svelte";
  import { ui } from "../lib/ui.svelte";
  import AccountForm from "./AccountForm.svelte";

  let { id }: { id: number } = $props();

  let createdId = $state<number | null>(null);
  const accountId = $derived(createdId ?? id);
  const account = $derived(app.accounts.find((a) => a.id === accountId) ?? null);
  // svelte-ignore state_referenced_locally
  const initial = account;

  async function remove() {
    if (!account) return;
    const sure = await ui.confirm({
      title: `Eliminare ${account.label}?`,
      text: "Si cancellano da questo dispositivo l'account, le credenziali e tutti gli arrivi, bozze comprese. I PDF delle ricevute restano nella cartella. Non si può annullare.",
      confirm: "Elimina",
      danger: true,
    });
    if (!sure) return;
    try {
      await deleteAccount(account.id);
      ui.toast("Account eliminato");
      nav.back();
      await app.refreshAccounts();
    } catch (error) {
      ui.fail(error);
    }
  }
</script>

<div class="page">
  <header>
    <button type="button" class="icon-btn" aria-label="Indietro" onclick={() => nav.back()}>
      <Icon name="back" />
    </button>
    <h1 tabindex="-1">{id === 0 ? "Nuovo account" : (account?.label ?? "Account")}</h1>
  </header>
  <div class="card">
    <AccountForm account={initial} onsaved={(saved) => (createdId = saved.id)} />
  </div>
  {#if account}
    <button type="button" class="btn plain danger" onclick={remove}>
      <Icon name="trash" size={20} />Elimina l'account
    </button>
  {/if}
</div>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-left: -0.75rem;
  }
</style>
