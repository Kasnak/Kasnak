// Visitor statistics of app.kasnak.org (D-111): one request when the page opens, never what is done in it.
// Not GoatCounter's own script: it also sends the page title, which holds the name of the open design.

/** The request that counts a visit; null anywhere else, so other copies of Kasnak Web count nothing. */
export const visitUrl = (host: string, referrer: string): string | null =>
  host === 'app.kasnak.org' ? `https://kasnak-app.goatcounter.com/count?p=/&t=Kasnak%20Web&r=${encodeURIComponent(referrer)}` : null;

export function countVisit(): void {
  const url = visitUrl(window.location.hostname, document.referrer);
  if (url) navigator.sendBeacon(url);
}
