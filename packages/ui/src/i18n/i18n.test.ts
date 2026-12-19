import { describe, expect, it } from 'vitest';
import { en } from './en';
import { tr } from './tr';
import { de } from './de';
import { es } from './es';
import { fr } from './fr';
import { createI18n, LANGUAGES, matchLanguage } from '.';
import { lessonsEn } from '../lessons/i18n';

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
// D-119: the lesson strings are mounted at runtime (English and Turkish; other languages fall back to English)
const usedKeys = flatten({ ...en, lessons: lessonsEn } as unknown as Tree);
const trKeys = flatten(tr as unknown as Tree);
// every language but English, with its strings (the beta ones are loaded on demand in the app)
const OTHERS = { tr, de, es, fr } as const;

/** Does `key` resolve (directly or as a plural form)? */
function has(map: Map<string, string>, key: string) {
  return map.has(key) || map.has(`${key}_one`) || map.has(`${key}_other`);
}

describe('translations', () => {
  it('lists exactly the languages that have strings', () => {
    expect(LANGUAGES.map((l) => l.id).sort()).toEqual(['en', ...Object.keys(OTHERS)].sort());
  });

  describe.each(Object.entries(OTHERS))('%s', (lang, strings) => {
    const keys = flatten(strings as unknown as Tree);

    it('has exactly the English keys', () => {
      expect([...keys.keys()].sort()).toEqual([...enKeys.keys()].sort());
    });

    it('keeps the same interpolation variables', () => {
      const vars = (s: string) => [...s.matchAll(/\{\{(\w+)\}\}/g)].map((m) => m[1]).sort();
      for (const [k, v] of enKeys) expect(vars(keys.get(k) ?? ''), `${lang}: ${k}`).toEqual(vars(v));
    });

    it('has no empty strings', () => {
      for (const [k, v] of keys) expect(v.trim().length, `${lang}: ${k}`).toBeGreaterThan(0);
    });

    it('translates every engine warning summary', () => {
      for (const [k, v] of enKeys) if (k.startsWith('warnings.codes.')) expect(keys.get(k), `${lang}: ${k}`).not.toBe(v);
    });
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
          if (!has(usedKeys, m[1])) missing.push(`${m[1]} (${file})`);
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

  it('loads a beta language when it is picked, English filling a missing key', async () => {
    const i18n = createI18n('en');
    expect(i18n.hasResourceBundle('de', 'translation')).toBe(false); // not bundled: its own chunk
    await i18n.changeLanguage('de');
    expect(i18n.language).toBe('de');
    expect(i18n.t('menu.file')).toBe('Datei');
    expect(i18n.t('props.multi', { count: 3 })).toBe('3 Objekte ausgewählt');
    expect(i18n.t('props.multi', { count: 1 })).toBe('1 Objekt ausgewählt');
    // a key the German strings lack shows the English text (a copy: the module's object stays whole)
    const bundle = structuredClone(i18n.getResourceBundle('de', 'translation')) as { menu: Record<string, string> };
    delete bundle.menu.undo;
    i18n.addResourceBundle('de', 'translation', bundle, false, true);
    expect(i18n.t('menu.undo')).toBe('Undo');
    expect(i18n.t('menu.redo')).toBe(de.menu.redo);
    await i18n.changeLanguage('fr');
    expect(i18n.t('props.multi', { count: 0 })).toBe('0 objet sélectionné'); // French: 0 is singular
    await i18n.changeLanguage('es');
    expect(i18n.t('menu.file')).toBe('Archivo');
  });

  it('picks our language from a stored choice or a system language tag', () => {
    expect(matchLanguage('de-AT')).toBe('de');
    expect(matchLanguage('fr_CA')).toBe('fr');
    expect(matchLanguage('ES')).toBe('es');
    expect(matchLanguage('tr')).toBe('tr');
    expect(matchLanguage('pt-BR')).toBeNull();
    expect(matchLanguage(undefined)).toBeNull();
    expect(matchLanguage(42)).toBeNull();
  });
});
