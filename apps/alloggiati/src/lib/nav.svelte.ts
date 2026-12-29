/**
 * Navigazione nella cronologia della WebView, così il tasto Indietro di Android
 * torna alla schermata precedente. Nell'URL non finisce nulla.
 */
export type CheckinStep = { step: "setup" } | { step: "guest"; index: number } | { step: "review" };

export type Route =
  | { view: "home" }
  | { view: "arrivals" }
  | { view: "arrival"; id: number }
  | { view: "receipts" }
  | { view: "settings" }
  /** `id` 0 per un nuovo account. */
  | { view: "account"; id: number }
  /** `session` resta uguale per tutta la compilazione, mentre `id` nasce dopo. */
  | ({ view: "checkin"; id: number | null; session: number } & CheckinStep);

interface Entry {
  route: Route;
  /** Posizione nella cronologia dell'app. */
  n: number;
}

const HOME: Route = { view: "home" };
const TABS = ["home", "arrivals", "receipts", "settings"];

function readEntry(state: unknown): Entry {
  if (typeof state === "object" && state !== null && "route" in state && "n" in state) {
    return state as Entry;
  }
  return { route: HOME, n: 0 };
}

class Nav {
  #entry = $state.raw<Entry>(readEntry(history.state));
  /** Durante un invio non si cambia schermata. */
  locked = $state(false);
  #afterPop: Route | null = null;
  #restoring = false;

  constructor() {
    history.replaceState(this.#entry, "");
    addEventListener("popstate", (event) => this.#popped(readEntry(event.state)));
  }

  get route(): Route {
    return this.#entry.route;
  }

  get position(): number {
    return this.#entry.n;
  }

  #popped(entry: Entry) {
    if (this.#restoring) {
      this.#restoring = false;
      return;
    }
    if (this.locked) {
      this.#restoring = true;
      history.go(this.#entry.n - entry.n);
      return;
    }
    this.#entry = entry;
    const target = this.#afterPop;
    this.#afterPop = null;
    if (target) this.replace(target);
  }

  go(route: Route) {
    if (this.locked) return;
    this.#entry = { route, n: this.#entry.n + 1 };
    history.pushState(this.#entry, "");
  }

  replace(route: Route) {
    this.#entry = { route, n: this.#entry.n };
    history.replaceState(this.#entry, "");
  }

  back() {
    if (this.locked) return;
    if (this.#entry.n > 0) history.back();
    else this.replace(HOME);
  }

  /** Cambio di scheda: da una scheda all'altra Indietro riporta sempre alla Home. */
  tab(route: Route) {
    if (this.locked || route.view === this.route.view) return;
    if (this.route.view !== "home" && TABS.includes(this.route.view)) this.replace(route);
    else this.go(route);
  }

  /** Lascia una procedura iniziata alla posizione `from`, che Indietro non riaprirà. */
  finish(from: number, route: Route) {
    const steps = this.#entry.n - from;
    if (steps > 0) {
      this.#afterPop = route;
      history.go(-steps);
    } else {
      this.replace(route);
    }
  }

  /** Come `finish`, tornando a dove la procedura era stata aperta. */
  leave(from: number) {
    if (this.locked) return;
    if (from > 0) history.go(from - 1 - this.#entry.n);
    else this.finish(from, HOME);
  }

  startCheckin(id: number | null = null, step: CheckinStep = { step: "setup" }) {
    this.go({ view: "checkin", id, session: Date.now(), ...step });
  }
}

export const nav = new Nav();
