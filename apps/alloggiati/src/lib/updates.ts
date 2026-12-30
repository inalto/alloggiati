/** Testi e calcoli dell'aggiornamento dell'app, senza stato. */
import type { UpdateProgress } from "./types";

/** Percentuale intera, o `null` se il server non dichiara la dimensione. */
export function percent(progress: UpdateProgress | null): number | null {
  if (!progress?.total) return null;
  return Math.min(100, Math.floor((100 * progress.downloaded) / progress.total));
}

/** Cambia solo tra una fase e l'altra, perché viene letto a voce. */
export function installStep(progress: UpdateProgress | null): string {
  return percent(progress) === 100
    ? "Installazione in corso: l'app si riavvia da sola"
    : "Scaricamento in corso";
}
