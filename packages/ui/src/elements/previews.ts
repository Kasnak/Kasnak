// Cached preview pictures (SVG data URLs) of library items: vector drawings from the objects
// (@kasnak/elements previewSvg) — instant, no engine call; monogram layouts are drawn from their
// sample initials with estimated letter sizes.

import { buildMonogram, getElement, getLayout, layoutFont, previewSvg, THREADS, plainThread } from '@kasnak/elements';
import type { ElementItem } from './insert';

const cache = new WeakMap<object, string>();
const layoutCache = new Map<string, string>();

const url = (svg: string) => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;

const SAMPLE_FONTS = ['kasnak-serif', 'kasnak-script', 'kasnak-slab', 'kasnak-block', 'kasnak-sans'];

/** Preview of a monogram layout with its sample initials. */
export function layoutPreview(layoutId: string): string {
  let u = layoutCache.get(layoutId);
  if (!u) {
    const l = getLayout(layoutId)!;
    const built = buildMonogram(
      {
        layout: l.id,
        letters: l.sample,
        font: layoutFont(l, SAMPLE_FONTS),
        height: 30,
        ornament: l.ornament,
        frame: l.frame,
        colours: { letters: plainThread(THREADS.navy), accent: plainThread(THREADS.wine), ornament: null, frame: plainThread(THREADS.gold) },
      },
      { box: () => null, element: getElement, id: () => 'p' },
    );
    u = url(previewSvg(built.objects, built.threads));
    layoutCache.set(layoutId, u);
  }
  return u;
}

/** Preview of a library item (data URL). */
export function itemPreview(item: ElementItem): string {
  if (item.layout) return layoutPreview(item.layout);
  const key = item.objects;
  let u = cache.get(key);
  if (!u) {
    u = url(previewSvg(item.objects, item.threads));
    cache.set(key, u);
  }
  return u;
}
