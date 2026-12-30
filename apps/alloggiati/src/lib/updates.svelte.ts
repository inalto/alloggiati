/** Aggiornamento dell'app, solo sul computer. Lo stato è comune a Home e Impostazioni. */
import {
  onUpdateProgress,
  toUiError,
  updateCheck,
  updateInstall,
  type UpdateInfo,
  type UpdateProgress,
} from "./api";
import { nav } from "./nav.svelte";

class Updates {
  /** Versione nuova trovata, a mano o dal controllo automatico. */
  info = $state.raw<UpdateInfo | null>(null);
  checking = $state(false);
  /** L'ultimo controllo a mano non ha trovato nulla. */
  upToDate = $state(false);
  checkError = $state<string | null>(null);
  installing = $state(false);
  installError = $state<string | null>(null);
  progress = $state.raw<UpdateProgress | null>(null);
  /** Versione per cui l'avviso nella Home è stato rimandato, fino alla prossima apertura. */
  #postponed = $state<string | null>(null);

  inHome = $derived(this.info !== null && this.info.version !== this.#postponed);

  found(info: UpdateInfo) {
    this.info = info;
    this.upToDate = false;
    this.checkError = null;
  }

  postpone() {
    this.#postponed = this.info?.version ?? null;
  }

  async check() {
    if (this.checking || this.installing) return;
    this.checking = true;
    this.upToDate = false;
    this.checkError = null;
    this.installError = null;
    try {
      const info = await updateCheck();
      if (info) this.found(info);
      else {
        this.info = null;
        this.upToDate = true;
      }
    } catch (error) {
      this.checkError = toUiError(error).message;
    } finally {
      this.checking = false;
    }
  }

  /** Se riesce l'app si riavvia. Intanto non si apre nulla che il riavvio interromperebbe. */
  async install() {
    if (this.installing || nav.locked) return;
    this.installing = true;
    this.installError = null;
    this.progress = null;
    nav.locked = true;
    let stop: (() => void) | undefined;
    try {
      // Senza avanzamento si può aggiornare lo stesso.
      stop = await onUpdateProgress((progress) => (this.progress = progress)).catch(() => undefined);
      await updateInstall();
    } catch (error) {
      this.installError = toUiError(error).message;
    } finally {
      stop?.();
      this.installing = false;
      nav.locked = false;
    }
  }
}

export const updates = new Updates();
