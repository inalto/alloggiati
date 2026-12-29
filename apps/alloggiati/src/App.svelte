<script lang="ts">
  import { tick } from "svelte";
  import Checkin from "./checkin/Checkin.svelte";
  import Icon, { type IconName } from "./components/Icon.svelte";
  import Notice from "./components/Notice.svelte";
  import Overlays from "./components/Overlays.svelte";
  import { app } from "./lib/app.svelte";
  import { nav, type Route } from "./lib/nav.svelte";
  import AccountPage from "./views/AccountPage.svelte";
  import ArrivalDetail from "./views/ArrivalDetail.svelte";
  import Arrivals from "./views/Arrivals.svelte";
  import Home from "./views/Home.svelte";
  import Onboarding from "./views/Onboarding.svelte";
  import Receipts from "./views/Receipts.svelte";
  import Settings from "./views/Settings.svelte";

  const TABS: { route: Route; label: string; icon: IconName; owns: Route["view"][] }[] = [
    { route: { view: "home" }, label: "Home", icon: "home", owns: ["home", "checkin"] },
    { route: { view: "arrivals" }, label: "Arrivi", icon: "list", owns: ["arrivals", "arrival"] },
    { route: { view: "receipts" }, label: "Ricevute", icon: "file", owns: ["receipts"] },
    { route: { view: "settings" }, label: "Impostazioni", icon: "gear", owns: ["settings", "account"] },
  ];

  void app.start();

  const route = $derived(nav.route);
  /** Durante la compilazione, sul telefono, in basso stanno i pulsanti della procedura. */
  const focused = $derived(route.view === "checkin");
  let main: HTMLElement | undefined = $state();

  /** Cambia con la schermata, non quando la bozza aperta riceve il suo numero. */
  const screen = $derived(JSON.stringify(route.view === "checkin" ? { ...route, id: null } : route));

  $effect(() => {
    void screen;
    void app.onboarding;
    if (!app.ready) return;
    void tick().then(() => {
      scrollTo(0, 0);
      main?.querySelector<HTMLElement>("h1")?.focus({ preventScroll: true });
    });
  });
</script>

{#if app.startupError}
  <main class="page">
    <h1 tabindex="-1">Alloggiati non si è avviata</h1>
    <Notice tone="bad" title={app.startupError.message} live>
      <p>I dati salvati non sono stati toccati.</p>
      {#snippet actions()}
        <button class="btn" type="button" onclick={() => app.start()}>Riprova</button>
      {/snippet}
    </Notice>
  </main>
{:else if !app.ready}
  <main class="starting" aria-busy="true">
    <span class="spinner"></span>
    <p>Apertura…</p>
  </main>
{:else if app.onboarding}
  <main bind:this={main}><Onboarding /></main>
{:else}
  <div class={["shell", { focused }]}>
    <nav aria-label="Principale">
      <p class="brand">Alloggiati</p>
      <ul>
        {#each TABS as tab (tab.label)}
          {const current = $derived(tab.owns.includes(route.view))}
          <li>
            <button
              type="button"
              aria-current={current ? "page" : undefined}
              disabled={nav.locked}
              onclick={() => nav.tab(tab.route)}
            >
              <span class="pill"><Icon name={tab.icon} /></span>
              {tab.label}
            </button>
          </li>
        {/each}
      </ul>
    </nav>
    <main bind:this={main}>
      {#if route.view === "home"}
        <Home />
      {:else if route.view === "arrivals"}
        <Arrivals />
      {:else if route.view === "arrival"}
        {#key route.id}<ArrivalDetail id={route.id} />{/key}
      {:else if route.view === "receipts"}
        <Receipts />
      {:else if route.view === "settings"}
        <Settings />
      {:else if route.view === "account"}
        {#key route.id}<AccountPage id={route.id} />{/key}
      {:else}
        {#key route.session}<Checkin {route} />{/key}
      {/if}
    </main>
  </div>
{/if}

<Overlays />

<style>
  .starting {
    display: grid;
    gap: 0.75rem;
    place-content: center;
    justify-items: center;
    min-height: 100dvh;
    color: var(--muted);
  }

  main {
    padding-top: var(--safe-top);
    padding-right: var(--safe-right);
    padding-left: var(--safe-left);
  }

  .brand {
    display: none;
  }

  .shell main {
    padding-bottom: calc(4.5rem + var(--safe-bottom));
  }

  nav {
    position: fixed;
    z-index: 10;
    right: 0;
    bottom: 0;
    left: 0;
    padding-bottom: var(--safe-bottom);
    border-top: 1px solid var(--line);
    background: var(--surface);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    max-width: 36rem;
    margin: 0 auto;
  }

  nav button {
    display: grid;
    gap: 0.125rem;
    justify-items: center;
    width: 100%;
    min-height: 4rem;
    padding: 0.375rem 0;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }

  nav button:focus-visible {
    outline-offset: -3px;
  }

  .pill {
    display: grid;
    place-items: center;
    width: 3.5rem;
    height: 1.875rem;
    border-radius: 1rem;
  }

  [aria-current] {
    color: var(--brand);
  }

  [aria-current] .pill {
    background: var(--brand-soft);
  }

  @media (max-width: 899px) {
    .focused nav {
      display: none;
    }

    .focused main {
      padding-bottom: 0;
    }
  }

  @media (min-width: 900px) {
    .shell {
      display: grid;
      grid-template-columns: 14.5rem minmax(0, 1fr);
      min-height: 100dvh;
    }

    .shell main {
      padding-bottom: 0;
    }

    nav {
      position: sticky;
      inset: 0 auto auto;
      height: 100dvh;
      padding: 1.5rem 0.75rem;
      border-top: 0;
      border-right: 1px solid var(--line);
    }

    .brand {
      display: block;
      padding: 0 0.875rem 1.25rem;
      color: var(--brand);
      font-size: 1.25rem;
      font-weight: 700;
      letter-spacing: -0.01em;
    }

    ul {
      grid-template-columns: 1fr;
      gap: 0.25rem;
    }

    nav button {
      display: flex;
      gap: 0.75rem;
      align-items: center;
      min-height: 48px;
      padding: 0 0.875rem;
      border-radius: var(--radius-small);
      font-size: 1rem;
    }

    nav button:hover:not(:disabled) {
      background: var(--sunken);
    }

    nav [aria-current] {
      background: var(--brand-soft);
    }

    .pill {
      width: auto;
      height: auto;
    }
  }
</style>
