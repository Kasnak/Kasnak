// The built-in element library: ornaments, frame samples and monogram layouts, with category names
// and an accent- and Turkish-aware search.

import { FRAMES } from './frames';
import { bakeAffine, boxToRect, objectsBox, translate } from './kit/objects';
import { stableUuid } from './kit/ids';
import { r3 } from './kit/vec';
import { LICENSE } from './kit/build';
import { MONOGRAM_LAYOUTS } from './monograms';
import { ORNAMENTS } from './ornaments';
import type { ElementCategory, ElementDef, LocalizedName } from './types';

export const CATEGORIES: ElementCategory[] = ['ornaments', 'nature', 'symbols', 'frames', 'monograms'];

export const CATEGORY_NAMES: Record<ElementCategory, LocalizedName> = {
  ornaments: { en: 'Ornaments', tr: 'Süslemeler' },
  nature: { en: 'Nature', tr: 'Doğa' },
  symbols: { en: 'Symbols', tr: 'Semboller' },
  frames: { en: 'Frames', tr: 'Çerçeveler' },
  monograms: { en: 'Monograms', tr: 'Monogramlar' },
};

/** Library entry of a frame: the frame built around its sample content box. */
function frameElement(id: string): ElementDef {
  const f = FRAMES.find((x) => x.id === id)!;
  const raw = f.build({ width: f.sample.width, height: f.sample.height, margin: f.margin, idPrefix: 'kasnak-frame' });
  // centred on (0, 0) like every element (an odd number of scallops is not symmetric)
  const b = raw.bounds;
  const m = translate(-(b.min.x + b.max.x) / 2, -(b.min.y + b.max.y) / 2);
  const objects = raw.objects.map((o) => bakeAffine(o, m));
  const built = { ...raw, objects, bounds: boxToRect(objectsBox(objects)!) };
  return {
    id: `kasnak.frame.${f.id}`,
    name: f.name,
    category: 'frames',
    tags: [...f.tags, 'frame', 'border', 'çerçeve', 'kenar'],
    threads: built.threads,
    objects: built.objects,
    size: { width: r3(built.bounds.max.x - built.bounds.min.x), height: r3(built.bounds.max.y - built.bounds.min.y) },
    frame: f.id,
    license: LICENSE,
  };
}

/** Library entry of a monogram layout (built on demand by the monogram designer). */
function layoutElement(id: string): ElementDef {
  const l = MONOGRAM_LAYOUTS.find((x) => x.id === id)!;
  return {
    id: `kasnak.monogram.${l.id}`,
    name: l.name,
    category: 'monograms',
    tags: [...l.tags, 'monogram', 'initials', 'monogram', 'baş harfler'],
    threads: [],
    objects: [],
    size: { width: 60, height: 50 },
    layout: l.id,
    license: LICENSE,
  };
}

/** Every built-in element, in library order. */
export const ELEMENTS: ElementDef[] = [...ORNAMENTS, ...FRAMES.map((f) => frameElement(f.id)), ...MONOGRAM_LAYOUTS.map((l) => layoutElement(l.id))];

export function getElement(id: string): ElementDef | undefined {
  return ELEMENTS.find((e) => e.id === id);
}

/** Group id used when an element is saved as a `.kas` design. */
export const elementGroupId = (id: string): string => stableUuid(`kasnak-element-group:${id}`);

/** Lower case without accents; Turkish dotted / dotless i fold to i ("cicek" finds "Çiçek"). */
export function fold(text: string): string {
  return text
    .replace(/İ/g, 'i')
    .replace(/I/g, 'i')
    .toLowerCase()
    .replace(/ı/g, 'i')
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '');
}

/** Elements whose names (both languages) or tags contain every word of `query`. */
export function searchElements<T extends Pick<ElementDef, 'name' | 'tags'>>(list: readonly T[], query: string): T[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return list.slice();
  return list.filter((e) => {
    const hay = fold(`${e.name.en} ${e.name.tr} ${e.tags.join(' ')}`);
    return words.every((w) => hay.includes(w));
  });
}
