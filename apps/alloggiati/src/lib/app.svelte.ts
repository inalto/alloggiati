/** Stato comune a tutte le schermate. */
import {
  appInfo,
  documentTypes,
  getSettings,
  listAccounts,
  onBackgroundUpdated,
  onUpdateAvailable,
  runDueTasks,
  saveSettings,
  toUiError,
  type Account,
  type AppInfo,
  type DocType,
  type Settings,
  type UiError,
} from "./api";
import { ui } from "./ui.svelte";
import { updates } from "./updates.svelte";

const ACCOUNT_KEY = "account";
/** Per accorgersi della mezzanotte ad app aperta. */
const DAY_CHECK_MS = 60_000;

class AppState {
  info = $state.raw<AppInfo | null>(null);
  accounts = $state.raw<Account[]>([]);
  settings = $state.raw<Settings | null>(null);
  docTypes = $state.raw<DocType[]>([]);
  startupError = $state.raw<UiError | null>(null);
  ready = $state(false);
  /** Resta attiva fino all'ultimo passo, anche se l'account esiste già. */
  onboarding = $state(false);
  /** Cambia quando i dati mostrati possono essere vecchi. */
  revision = $state(0);
  #accountId = $state(Number(localStorage.getItem(ACCOUNT_KEY)) || 0);
  #saving: Promise<unknown> = Promise.resolve();
  #listening = false;

  account = $derived(this.accounts.find((a) => a.id === this.#accountId) ?? this.accounts[0] ?? null);
  today = $derived(this.info?.today ?? "");
  mobile = $derived(this.info?.mobile ?? false);

  selectAccount(id: number) {
    this.#accountId = id;
    localStorage.setItem(ACCOUNT_KEY, String(id));
  }

  accountLabel(id: number): string {
    return this.accounts.find((a) => a.id === id)?.label ?? "";
  }

  changed() {
    this.revision++;
  }

  async start() {
    this.startupError = null;
    this.ready = false;
    try {
      const info = await appInfo();
      this.info = info;
      if (info.startupError) throw info.startupError;
      [this.accounts, this.settings, this.docTypes] = await Promise.all([
        listAccounts(),
        getSettings(),
        documentTypes(),
      ]);
      this.onboarding = this.accounts.length === 0;
      this.ready = true;
    } catch (error) {
      this.startupError = toUiError(error);
      return;
    }
    if (!this.#listening) {
      this.#listening = true;
      this.#listen();
    }
    this.#resume();
  }

  #listen() {
    onBackgroundUpdated(() => this.changed()).catch(() => undefined);
    if (!this.mobile) onUpdateAvailable((info) => updates.found(info)).catch(() => undefined);
    document.addEventListener("visibilitychange", () => {
      if (document.visibilityState === "visible") this.#resume();
    });
    setInterval(() => void this.#refreshDay(), DAY_CHECK_MS);
  }

  async #refreshDay() {
    try {
      const info = await appInfo();
      if (info.today !== this.today) {
        this.info = info;
        this.changed();
      }
    } catch {
      // Si riprova al prossimo giro.
    }
  }

  /** Sul telefono non c'è un'attività periodica: si recupera a ogni apertura. */
  async #resume() {
    await this.#refreshDay();
    if (!this.mobile || !this.accounts.length) return;
    try {
      const report = await runDueTasks();
      if (report.syncs.length || report.purged) this.changed();
    } catch {
      // L'esito dell'ultima sincronizzazione è comunque visibile nella Home.
    }
  }

  async refreshAccounts() {
    this.accounts = await listAccounts();
    if (!this.accounts.length) this.onboarding = true;
    this.changed();
  }

  async refreshInfo() {
    this.info = await appInfo();
  }

  /** Dopo una modifica fatta da Rust, senza intrecciarsi con i salvataggi in corso. */
  reloadSettings(): Promise<void> {
    const reload = this.#saving.then(async () => {
      this.settings = await getSettings();
    });
    this.#saving = reload.catch(() => undefined);
    return reload;
  }

  /** Salva una modifica per volta: due interruttori toccati in fretta non si annullano. */
  updateSettings(patch: Partial<Settings>): Promise<boolean> {
    const save = this.#saving.then(async () => {
      if (!this.settings) return false;
      const previous = this.settings;
      this.settings = { ...previous, ...patch };
      try {
        this.settings = await saveSettings(this.settings);
        return true;
      } catch (error) {
        this.settings = previous;
        ui.fail(error);
        return false;
      }
    });
    this.#saving = save;
    return save;
  }
}

export const app = new AppState();
