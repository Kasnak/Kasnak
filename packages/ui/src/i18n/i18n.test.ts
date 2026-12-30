import { afterEach, describe, expect, it, vi as vitest } from 'vitest';
import { en } from './en';
import { tr } from './tr';
import { de } from './de';
import { es } from './es';
import { fr } from './fr';
import { zhHans } from './zh-Hans';
import { zhHant } from './zh-Hant';
import { ja } from './ja';
import { ko } from './ko';
import { ru } from './ru';
import { uk } from './uk';
import { el } from './el';
import { vi } from './vi';
import { ar } from './ar';
import { he } from './he';
import { hi } from './hi';
import { th } from './th';
import { createI18n, languageDir, LANGUAGES, matchLanguage } from '.';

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
// every language but English, with its strings (the beta ones are loaded on demand in the app)
const OTHERS = { tr, de, es, fr, 'zh-Hans': zhHans, 'zh-Hant': zhHant, ja, ko, ru, uk, el, vi, ar, he, hi, th } as const;

const PLURAL = /_(zero|one|two|few|many|other)$/;
/** English plural keys by their base ("props.multi" → its forms' {{variables}}). */
const enPlurals = new Map<string, Set<string>>();
for (const [k, v] of enKeys) {
  const m = k.match(PLURAL);
  if (m) enPlurals.set(k.slice(0, -m[0].length), new Set([...(enPlurals.get(k.slice(0, -m[0].length)) ?? []), ...vars(v)]));
}
function vars(s: string) {
  return [...s.matchAll(/\{\{(\w+)\}\}/g)].map((m) => m[1]).sort();
}
/**
 * The keys a language must have: English's, with each count in the language's own plural forms —
 * those whole numbers use (Russian one / few / many, Arabic all six, Japanese only other), plus
 * "other" and, where English has one, "zero" (i18next asks for it for 0 in every language, D-116).
 */
function expectedKeys(lang: string): string[] {
  const rules = new Intl.PluralRules(lang);
  const forms = new Set(['other']);
  for (let n = 0; n <= 1000; n++) forms.add(rules.select(n));
  const keys = [...enKeys.keys()].filter((k) => !(PLURAL.test(k) && enPlurals.has(k.replace(PLURAL, ''))));
  for (const base of enPlurals.keys()) {
    for (const f of forms) keys.push(`${base}_${f}`);
    if (enKeys.has(`${base}_zero`) && !forms.has('zero')) keys.push(`${base}_zero`);
  }
  return keys.sort();
}

/** The words for a mouse and what it does. */
const MOUSE = {
  en: /click|\bmouse|\bwheel (?!:)|hover|\bpointer|\bpoint at\b|\bscroll or\b/i,
  tr: /t[ıi]kla|fare |tekerle|işaretçi/i,
  de: /klick|\bmaus|mausrad|zeiger/i,
  es: /\bclic|\bratón|puntero|\brueda/i,
  fr: /cliqu|\bclic|souris|pointeur|molette/i,
  'zh-Hans': /点击|单击|双击|右键|鼠标|滚轮|指针/,
  'zh-Hant': /點擊|按一下|按兩下|點按兩下|右鍵|滑鼠|滾輪|指標/,
  ja: /クリック|マウス|ホイール|ポインタ/,
  ko: /클릭|마우스|휠|포인터/,
  ru: /щ[её]лк|клик|мыш|колес|указател/i,
  uk: /клац|клік|миш|коліщ|вказівник/i,
  el: /κλικ|ποντίκι|τροχ|δείκτη/i,
  vi: /nhấp|bấm chuột|chuột|con trỏ/i,
  ar: /نقر|انقر|الفأرة|الماوس|عجلة|المؤشر/,
  he: /לחיצה|לחץ|לחצו|עכבר|גלגלת/,
  hi: /क्लिक|माउस|पॉइंटर|व्हील/,
  th: /คลิก|เมาส์|ล้อ|ตัวชี้/,
};
/** Texts with those words that nobody sees with a finger. */
function notOnTouch(key: string): boolean {
  // hints of the status bar, which hides them there; the help card shows `hints.<tool>` of a tool without a text of its own
  if (/^((builders|decor|draw|lettering)\.hints\.|canvasK1\.hint_|comments\.hint$)/.test(key)) return true;
  if (key.startsWith('hints.')) return !enKeys.has(key.replace('hints', 'tools')) || enKeys.has(`shell.help.topics.${key.slice(6)}.how`);
  return [
    // tooltips
    'builders.pivot', 'library.import.chipTitle', 'elements.panel.tileHint', 'elements.panel.frameHint', 'elements.panel.monogramHint',
    'issues.stepHint', 'draw.flyout.open', 'mcp.statusTip', 'tools.toleranceHint', 'tools.nodesTip', 'tabs.renameHint', 'arr.groups.nameHint', 'arr.solo.hint',
    // the bar of the tap order shows arr.clickOrder.hint_touch instead
    'arr.clickOrder.status_one', 'arr.clickOrder.status_other',
    'library.usb.remember', // USB sticks: computers only
    'lettering.fonts.previewHint', // canHover()
    'shell.help.topics.canvas.how', 'decor.pin.hint', // shown nowhere
    'keywords.arrange_clickOrder', // for the search
    'prod.harmony.hint.complementary', 'prod.harmony.hint.analogous', // the colour wheel
  ].includes(key);
}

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

    it('has exactly the English keys, with its own plural forms', () => {
      expect([...keys.keys()].sort()).toEqual(expectedKeys(lang));
    });

    it('keeps the same interpolation variables', () => {
      for (const [k, v] of keys) {
        const base = k.replace(PLURAL, '');
        // a plural form may leave {{count}} out ("one object"), but uses no variable English lacks
        if (PLURAL.test(k) && enPlurals.has(base)) for (const x of vars(v)) expect(enPlurals.get(base), `${lang}: ${k}`).toContain(x);
        else expect(vars(v), `${lang}: ${k}`).toEqual(vars(enKeys.get(k) ?? ''));
      }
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

  describe('on touch screens', () => {
    afterEach(() => vitest.unstubAllGlobals());

    it('no text speaks of a mouse: each that does has another one in touch.ts, or is never seen there', () => {
      const missing = [...enKeys].filter(([k, v]) => !k.startsWith('touch.') && MOUSE.en.test(v) && !enKeys.has(`touch.${k}`) && !enKeys.has(`${k}_touch`) && !notOnTouch(k));
      expect(missing).toEqual([]);
    });

    it('every text of touch.ts takes the place of another', () => {
      for (const k of Object.keys(en.touch)) expect(enKeys.has(k), k).toBe(true);
    });

    it.each(Object.entries({ en, ...OTHERS }))('%s: its touch texts have no word for a mouse, and as many lines as the English ones', (lang, strings) => {
      for (const [k, v] of flatten(strings as unknown as Tree)) {
        if (!k.startsWith('touch.') && !k.endsWith('_touch')) continue;
        expect(v, `${lang}: ${k}`).not.toMatch(MOUSE[lang as keyof typeof MOUSE]);
        expect(v.split(/\n| · /).length, `${lang}: ${k}`).toBe(enKeys.get(k)!.split(/\n| · /).length);
      }
    });

    it('shows them there, also in a language loaded later; computers keep theirs', async () => {
      const text = async (lang: 'en' | 'tr' | 'de') => {
        const i18n = createI18n('en');
        await i18n.changeLanguage(lang);
        return i18n.t('palette.newHint');
      };
      vitest.stubGlobal('matchMedia', (q: string) => ({ matches: q === '(pointer: coarse)' }));
      for (const [lang, strings] of [['en', en], ['tr', tr], ['de', de]] as const) expect(await text(lang)).toBe(strings.touch['palette.newHint']);
      vitest.unstubAllGlobals();
      for (const [lang, strings] of [['en', en], ['tr', tr], ['de', de]] as const) expect(await text(lang)).toBe(strings.palette.newHint);
    });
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

  it('uses each language\'s own plural forms (D-116)', async () => {
    const i18n = createI18n('en');
    await i18n.changeLanguage('ru');
    const form = (lang: string, n: number) => `multi_${new Intl.PluralRules(lang).select(n)}` as 'multi_other';
    for (const n of [1, 3, 5, 21]) expect(i18n.t('props.multi', { count: n })).toBe(ru.props[form('ru', n)].replace('{{count}}', String(n)));
    await i18n.changeLanguage('ar');
    for (const n of [0, 1, 2, 3, 11, 100]) expect(i18n.t('props.multi', { count: n })).toBe(ar.props[form('ar', n)].replace('{{count}}', String(n)));
    await i18n.changeLanguage('zh-Hant');
    expect(i18n.language).toBe('zh-Hant');
    expect(i18n.t('props.multi', { count: 1 })).toBe(zhHant.props.multi_other.replace('{{count}}', '1'));
    expect(i18n.t('menu.file')).toBe(zhHant.menu.file);
  });

  it('picks our language from a stored choice or a system language tag', () => {
    expect(matchLanguage('de-AT')).toBe('de');
    expect(matchLanguage('fr_CA')).toBe('fr');
    expect(matchLanguage('ES')).toBe('es');
    expect(matchLanguage('tr')).toBe('tr');
    expect(matchLanguage('pt-BR')).toBeNull();
    // D-116: script and region pick the Chinese; old Hebrew code
    expect(matchLanguage('zh-CN')).toBe('zh-Hans');
    expect(matchLanguage('zh')).toBe('zh-Hans');
    expect(matchLanguage('zh-Hans')).toBe('zh-Hans');
    expect(matchLanguage('zh-TW')).toBe('zh-Hant');
    expect(matchLanguage('zh-hk')).toBe('zh-Hant');
    expect(matchLanguage('zh-Hant-TW')).toBe('zh-Hant');
    expect(matchLanguage('ja-JP')).toBe('ja');
    expect(matchLanguage('ar-EG')).toBe('ar');
    expect(matchLanguage('iw')).toBe('he');
    expect(matchLanguage('th-TH')).toBe('th');
    expect(languageDir('ar')).toBe('rtl');
    expect(languageDir('he')).toBe('rtl');
    expect(languageDir('ja')).toBe('ltr');
    expect(matchLanguage(undefined)).toBeNull();
    expect(matchLanguage(42)).toBeNull();
  });
});
