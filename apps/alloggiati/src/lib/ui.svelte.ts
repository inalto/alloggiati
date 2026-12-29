/** Messaggi brevi e richieste di conferma, mostrati da `Overlays.svelte`. */
import { toUiError } from "./api";

export interface Toast {
  id: number;
  text: string;
  tone: "ok" | "error";
}

export interface ConfirmOptions {
  title: string;
  text: string;
  confirm: string;
  danger?: boolean;
}

const VISIBLE_MS = { ok: 4000, error: 8000 };

class Ui {
  toasts = $state<Toast[]>([]);
  question = $state.raw<(ConfirmOptions & { answer: (yes: boolean) => void }) | null>(null);
  #nextId = 1;

  toast(text: string, tone: Toast["tone"] = "ok") {
    const id = this.#nextId++;
    this.toasts = [...this.toasts.slice(-2), { id, text, tone }];
    setTimeout(() => this.dismiss(id), VISIBLE_MS[tone]);
  }

  fail(error: unknown) {
    this.toast(toUiError(error).message, "error");
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  confirm(options: ConfirmOptions): Promise<boolean> {
    this.question?.answer(false);
    return new Promise((done) => {
      this.question = {
        ...options,
        answer: (yes) => {
          this.question = null;
          done(yes);
        },
      };
    });
  }
}

export const ui = new Ui();
