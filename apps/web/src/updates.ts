// New versions of Kasnak Web. Every visit loads the newest one; a page that stays open asks now and then,
// and the UI's update button reloads it (open designs are kept and come back, see installUpdate).
import type { UpdatesApi } from '@kasnak/engine-api';

/** The version the page was built from; vite.config.ts writes it into index.html. */
export const versionIn = (html: string): string | null => /<meta name="kasnak-version" content="([^"]+)"/.exec(html)?.[1] ?? null;

export function webUpdates(current: string, reload: () => void = () => window.location.reload()): UpdatesApi {
  return {
    reloads: true,
    async check() {
      // The same address a reload asks for, so an update is offered only when a reload brings it.
      // `no-store` also passes the service worker by (vite.config.ts).
      const r = await fetch('./', { cache: 'no-store' });
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      const version = versionIn(await r.text());
      return version && version !== current ? { version } : null;
    },
    async install() {
      reload();
    },
  };
}
