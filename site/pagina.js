// Evidenzia il download per il sistema del visitatore. Senza script la pagina funziona lo stesso.
(() => {
  const ua = navigator.userAgent;
  let sistema = null;
  if (/Android/i.test(ua)) sistema = "android";
  else if (/iPhone|iPad|iPod/i.test(ua)) sistema = "iphone";
  // L'iPad si presenta come un Mac, ma con lo schermo tattile.
  else if (/Macintosh/i.test(ua)) sistema = navigator.maxTouchPoints > 1 ? "iphone" : "macos";
  else if (/Windows/i.test(ua)) sistema = "windows";
  else if (/Linux/i.test(ua)) sistema = "linux";

  const scheda = sistema && document.querySelector(`[data-sistema="${sistema}"]`);
  if (!scheda) return;
  scheda.classList.add("tuo");
  const nota = document.createElement("p");
  nota.className = "tuo-nota";
  nota.textContent = "Il sistema che stai usando";
  scheda.querySelector("h3").after(nota);
})();
