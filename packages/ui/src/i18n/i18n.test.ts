import { describe, expect, it } from 'vitest';
import { en } from './en';
import { tr } from './tr';
import { createI18n } from '.';

type Tree = { [k: string]: string | Tree };

function flatten(t: Tree, prefix = ''): Map<string, string> {
  const out = new Map<string, string>();
  for (const [k, v] of Object.entries(t)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (typeof v === 'string') out.set(key, v);
    else for (const [kk, vv] of flatten(v, key)) out.set(kk, vv);
  }
  return out;
}

// All UI sources as text (Vite glob import; tests and the mock engine excluded).
const SOURCES = import.meta.glob(['../**/*.{ts,tsx}', '!../**/*.test.*', '!../testing/**'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const enKeys = flatten(en as unknown as Tree);
const trKeys = flatten(tr as unknown as Tree);

/** Does `key` resolve (directly or as a plural form)? */
function has(map: Map<string, string>, key: string) {
  return map.has(key) || map.has(`${key}_one`) || map.has(`${key}_other`);
}

describe('translations', () => {
  it('English and Turkish have exactly the same keys', () => {
    expect([...trKeys.keys()].sort()).toEqual([...enKeys.keys()].sort());
  });

  it('keeps the same interpolation variables', () => {
    const vars = (s: string) => [...s.matchAll(/\{\{(\w+)\}\}/g)].map((m) => m[1]).sort();
    for (const [k, v] of enKeys) expect(vars(trKeys.get(k) ?? ''), k).toEqual(vars(v));
  });

  it('has no empty strings', () => {
    for (const [k, v] of trKeys) expect(v.trim().length, k).toBeGreaterThan(0);
  });

  it('every literal key used in the source exists', () => {
    const missing: string[] = [];
    const keyRe = /\bt\(\s*'([a-zA-Z][\w.-]*)'/g;
    const labelRe = /\b(?:label|labelKey):\s*'([a-z]+\.[\w.]+)'/g;
    const hintRe = /'((?:hints|cmd|shapes)\.[\w]+)'/g;
    expect(Object.keys(SOURCES).length).toBeGreaterThan(30);
    for (const [file, src] of Object.entries(SOURCES)) {
      for (const re of [keyRe, labelRe, hintRe]) {
        for (const m of src.matchAll(re)) {
          if (!has(enKeys, m[1])) missing.push(`${m[1]} (${file})`);
        }
      }
    }
    expect(missing).toEqual([]);
  });

  it('covers dynamic keys built from known ids', () => {
    const dyn = [
      ...['select', 'hand', 'rect', 'ellipse', 'polygon', 'star', 'line', 'pen', 'freehand', 'satin', 'text', 'nodes', 'measure'].map((x) => `tools.${x}`),
      ...['rect', 'ellipse', 'polygon', 'star'].flatMap((x) => [`hints.${x}`, `shapes.${x}`]),
      ...['run', 'satin', 'fill', 'contour', 'applique', 'manual', 'imported'].flatMap((x) => [`stitch.${x}`, `stitchHint.${x}`]),
      ...['auto', 'none', 'manual'].map((x) => `underlay.${x}Hint`),
      ...['center_run', 'edge_run', 'zig_zag', 'double_zig_zag', 'tatami'].map((x) => `underlay.kinds.${x}`),
      ...['back_and_forth', 'triangle', 'none'].map((x) => `locks.styles.${x}`),
      ...['light', 'standard', 'strong'].map((x) => `fabric.underlay.${x}`),
      ...['info', 'warning', 'error'].map((x) => `warnings.severity.${x}`),
      ...['auto', 'satin', 'fill', 'run', 'outline'].map((x) => `text.glyph.${x}`), // ui-k45 (D-64)
      ...['nameArc', 'heart', 'starPatch'].flatMap((x) => [`templates.${x}`, `templates.${x}Sub`]),
      ...['file', 'edit', 'arrange', 'view', 'tools', 'help'].map((x) => `menu.${x}`),
      'entry.entry',
      'entry.exit',
      'choices.repeats.1',
      'choices.repeats.3',
      'choices.stagger.4',
      ...['length', 'repeats', 'width', 'spacing', 'pull_comp', 'pull_comp_percent', 'short_stitches', 'split_width', 'angle_deg', 'stitch_length', 'stagger', 'min_segment', 'travel_inset', 'spiral', 'inward', 'tack_down_width', 'cover_width', 'cover_spacing', 'stops'].map((x) => `params.${x}`),
    ];
    for (const k of dyn) {
      expect(has(enKeys, k), k).toBe(true);
      expect(has(trKeys, k), k).toBe(true);
    }
  });

  it('switches language and pluralises', async () => {
    const i18n = createI18n('en');
    expect(i18n.t('menu.file')).toBe('File');
    expect(i18n.t('props.multi', { count: 3 })).toBe('3 objects selected');
    await i18n.changeLanguage('tr');
    expect(i18n.t('menu.file')).toBe('Dosya');
    expect(i18n.t('props.multi', { count: 3 })).toBe('3 nesne seçili');
  });
});
