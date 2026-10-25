// An element as a whole `.kas` design (design.json, kasnak-core `Design`): the same fragment with
// meta, default settings and one group. Used by tests, the demo and anyone who wants to open an
// element on its own or ship the library as files.

import { DEFAULTS_VERSION, type Design } from '@kasnak/engine-api';
import { elementGroupId } from './catalog';
import type { ElementDef } from './types';

export function elementDesign(el: ElementDef, lang: 'en' | 'tr' = 'en'): Design {
  const objects = structuredClone(el.objects);
  return {
    meta: { name: el.name[lang], author: 'Kasnak', notes: `Kasnak element ${el.id} · ${el.license} · original artwork`, created: null, modified: null },
    settings: {
      machine: 'generic-vp3',
      hoop: null,
      fabric: 'woven-cotton',
      travel_threshold: 2,
      trim_threshold: null,
      thread_chart: null,
      defaults_version: DEFAULTS_VERSION,
    },
    palette: el.threads.map((t) => ({ ...t })),
    objects,
    groups: objects.length > 1 ? [{ id: elementGroupId(el.id), name: el.name[lang], members: objects.map((o) => o.id) }] : [],
  };
}
