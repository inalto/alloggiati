/** Nome del computer a cui andrebbero le foto, o `null` se è questo. */
export function remoteHost(url: string): string | null {
  let host: string;
  try {
    host = new URL(url.trim()).hostname.toLowerCase();
  } catch {
    // Lo rifiuta il salvataggio, con il suo messaggio.
    return null;
  }
  const local =
    host === "localhost" || host.endsWith(".localhost") || host === "[::1]" || /^127(\.\d{1,3}){3}$/.test(host);
  return local || !host ? null : host;
}

/** Vero se le foto andrebbero in rete senza cifratura. */
export const isPlainHttp = (url: string) => url.trim().toLowerCase().startsWith("http://");
