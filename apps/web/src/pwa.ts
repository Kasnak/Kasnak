// Service worker registration (production builds only; dev never caches).

export function registerServiceWorker(): void {
  if (!import.meta.env.PROD || !('serviceWorker' in navigator)) return;
  const register = () => {
    // Relative to the page, so the app works under any path (e.g. /app/).
    navigator.serviceWorker.register('./sw.js').catch((e: unknown) => {
      console.warn('[kasnak] service worker registration failed (offline use unavailable)', e);
    });
  };
  // Register after the first load so precaching does not compete with startup.
  if (document.readyState === 'complete') register();
  else window.addEventListener('load', register, { once: true });
}
