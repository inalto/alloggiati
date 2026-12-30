<!-- Dati di accesso di una struttura: usato dal primo avvio e dalle impostazioni. -->
<script lang="ts">
  import {
    loginCheck,
    refreshApartments,
    saveAccount,
    toUiError,
    type Account,
    type AccountKind,
    type UiError,
  } from "../lib/api";
  import Notice from "../components/Notice.svelte";
  import Segmented from "../components/Segmented.svelte";
  import TextField from "../components/TextField.svelte";
  import { app } from "../lib/app.svelte";
  import ApartmentSelect from "./ApartmentSelect.svelte";

  let {
    account,
    onsaved,
    onverified,
  }: {
    account: Account | null;
    /** Salvato nell'app; l'accesso può ancora fallire. */
    onsaved?: (account: Account) => void;
    onverified?: (account: Account) => void;
  } = $props();

  // Valori iniziali del modulo: poi comanda chi scrive.
  // svelte-ignore state_referenced_locally
  let saved = $state.raw(account);
  // svelte-ignore state_referenced_locally
  let label = $state(account?.label ?? "");
  // svelte-ignore state_referenced_locally
  let username = $state(account?.username ?? "");
  // svelte-ignore state_referenced_locally
  let kind = $state<AccountKind>(account?.kind ?? "single");
  // svelte-ignore state_referenced_locally
  let defaultApartment = $state(account?.defaultApartment ?? null);
  let password = $state("");
  let wskey = $state("");
  let apartmentsRevision = $state(0);

  let phase = $state<"idle" | "saving" | "checking">("idle");
  let missing = $state<{ username?: string; password?: string; wskey?: string }>({});
  let error = $state.raw<UiError | null>(null);
  let loginError = $state.raw<UiError | null>(null);
  let verified = $state(false);
  let form: HTMLFormElement | undefined = $state();

  const busy = $derived(phase !== "idle");
  const changing = $derived(password !== "" || wskey.trim() !== "");

  function validate(): boolean {
    const required = saved === null || changing;
    missing = {
      username: username.trim() ? undefined : "Inserisci il nome utente",
      password: required && !password ? "Inserisci la password" : undefined,
      wskey: required && !wskey.trim() ? "Inserisci la WSKEY" : undefined,
    };
    const first = (["username", "password", "wskey"] as const).find((f) => missing[f]);
    if (first) form?.querySelector<HTMLElement>(`#account-${first}`)?.focus();
    return !first;
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    error = null;
    loginError = null;
    verified = false;
    if (busy || !validate()) return;
    phase = "saving";
    try {
      const result = await saveAccount(
        { id: saved?.id ?? 0, label, username, kind, defaultApartment },
        changing ? { password, wskey: wskey.trim() } : null,
      );
      saved = result;
      label = result.label;
      username = result.username;
      password = "";
      wskey = "";
      await app.refreshAccounts();
      onsaved?.(result);
    } catch (e) {
      error = toUiError(e);
      phase = "idle";
      return;
    }
    await check();
  }

  async function check() {
    if (!saved) return;
    phase = "checking";
    loginError = null;
    try {
      await loginCheck(saved.id);
      if (saved.kind === "apartments") {
        await refreshApartments(saved.id);
        apartmentsRevision++;
      }
      verified = true;
      onverified?.(saved);
    } catch (e) {
      loginError = toUiError(e);
    } finally {
      phase = "idle";
      app.changed();
    }
  }
</script>

<form bind:this={form} onsubmit={submit} novalidate>
  <TextField
    id="account-username"
    label="Nome utente"
    hint="Quello con cui entri in Alloggiati Web, per esempio BA000123"
    value={username}
    oninput={(v) => (username = v)}
    error={missing.username}
    upper
    maxlength={50}
  />
  <TextField
    id="account-password"
    label="Password"
    secret
    value={password}
    oninput={(v) => (password = v)}
    error={missing.password}
    hint={saved ? "Lascia vuoto per non cambiarla." : undefined}
    placeholder={saved ? "Già salvata" : undefined}
  />
  <TextField
    id="account-wskey"
    label="WSKEY"
    hint={(saved ? "Lascia vuoto per non cambiarla. " : "") +
      'Sul portale: menu utente, "Chiave Web Service". Va rigenerata ogni volta che cambi la password.'}
    secret
    value={wskey}
    oninput={(v) => (wskey = v)}
    error={missing.wskey}
    placeholder={saved ? "Già salvata" : undefined}
  />
  <Segmented
    id="account-kind"
    label="Tipo di utenza"
    value={kind}
    options={[
      { value: "single", label: "Una struttura", note: "hotel, B&B, casa" },
      { value: "apartments", label: "Più appartamenti", note: "gestione appartamenti" },
    ]}
    onchange={(v) => (kind = v)}
  />
  {#if kind === "apartments" && saved?.kind === "apartments"}
    {#key apartmentsRevision}
      <ApartmentSelect
        id="account-apartment"
        label="Appartamento predefinito"
        accountId={saved.id}
        value={defaultApartment}
        none="Da scegliere ogni volta"
        onchange={(v) => (defaultApartment = v)}
      />
    {/key}
  {/if}
  <TextField
    id="account-label"
    label="Nome da mostrare (facoltativo)"
    value={label}
    oninput={(v) => (label = v)}
    placeholder="Per esempio B&B Il Faro"
    maxlength={60}
  />

  {#if error}<Notice tone="bad" title={error.message} live />{/if}
  {#if loginError}
    <Notice tone="bad" title="Accesso non riuscito" live>
      <p>{loginError.message}</p>
      <p>
        {loginError.kind === "network" || loginError.kind === "maintenance"
          ? "I dati sono salvati: riprova quando il servizio è raggiungibile."
          : "I dati sono salvati: controllali e riprova. Dopo un cambio password serve una nuova WSKEY."}
      </p>
    </Notice>
  {/if}
  {#if verified}<Notice tone="good" title="Accesso riuscito" live />{/if}

  <button class="btn primary wide" type="submit" disabled={busy}>
    {#if busy}<span class="spinner"></span>{/if}
    {phase === "checking" ? "Provo l'accesso…" : phase === "saving" ? "Salvo…" : "Salva e prova l'accesso"}
  </button>
  <p class="small muted">
    Password e WSKEY restano nel portachiavi di questo dispositivo e servono solo per il portale.
  </p>
</form>

<style>
  form {
    display: grid;
    gap: 1.25rem;
  }
</style>
