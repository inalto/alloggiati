import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig, loadEnv } from "vite";

// Impostato da `cargo tauri android|ios dev` per raggiungere il computer dal telefono.
const host = process.env.TAURI_DEV_HOST;

export default defineConfig(({ mode }) => ({
  plugins: [svelte()],
  // Sempre definita, così il ramo di prova viene eliminato dalla build vera.
  define: {
    "import.meta.env.VITE_MOCK": JSON.stringify(loadEnv(mode, import.meta.dirname).VITE_MOCK ?? ""),
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || "localhost",
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    // WebView di sistema: Chromium recente o WebKit di macOS/iOS.
    target: ["chrome111", "safari16.4"],
    // La CSP non ammette script o font incorporati come data:.
    assetsInlineLimit: 0,
  },
}));
