import { toUiError, type UiError } from "./api";

/** Dati di una schermata: tiene solo la risposta alla richiesta più recente. */
export class Loader<T> {
  data = $state.raw<T | null>(null);
  error = $state.raw<UiError | null>(null);
  loading = $state(true);
  #latest = 0;

  async run(load: () => Promise<T>): Promise<void> {
    const request = ++this.#latest;
    this.loading = true;
    try {
      const data = await load();
      if (request !== this.#latest) return;
      this.data = data;
      this.error = null;
    } catch (error) {
      if (request !== this.#latest) return;
      this.error = toUiError(error);
    }
    this.loading = false;
  }
}
