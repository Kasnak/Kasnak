// ui-fn (arrange/digitize), audit: every warning code the engine sends has an English and a Turkish
// text, so no engine English shows in the Turkish interface. The codes are read from the engine
// sources (crates/kasnak-engine/src/*.rs and the web build's limit warnings in kasnak-wasm): a new
// engine warning without a Turkish text fails here. Hooping and other codes whose message carries
// a name or a count get it in the Turkish text too.

import { describe, expect, it } from 'vitest';
import type { Warning } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { WARNING_ARGS, warningText } from './labels';
import { ROSTER_REFUSALS, rosterRefusal } from '../lettering/commands';

const engineSources = import.meta.glob<string>(['../../../../crates/kasnak-engine/src/*.rs', '../../../../crates/kasnak-wasm/src/*.rs'], {
  query: '?raw',
  import: 'default',
  eager: true,
});

/** Warning codes in the engine's (non-test) sources. */
function engineCodes(): Map<string, string> {
  const out = new Map<string, string>();
  for (const [file, text] of Object.entries(engineSources)) {
    if (/[\\/]tests[^\\/]*\.rs$/.test(file)) continue;
    const add = (code: string) => out.set(code, file.replace(/^.*crates[\\/]/, ''));
    // warn(Severity::Warning, "code", …) · warning(Severity::Info, "code", …) · warning("code", …) (wasm limits)
    for (const m of text.matchAll(/\bwarn(?:ing)?\(\s*(?:Severity::\w+\s*,\s*)?"([a-z][a-z0-9_]*)"/g)) add(m[1]);
    // codes chosen in a match before one warn() call: `Kind => ("code", format!(…))` (lace checks)
    for (const m of text.matchAll(/=>\s*\(\s*"([a-z][a-z0-9_]*)"\s*,\s*format!/g)) add(m[1]);
  }
  return out;
}

const en = createI18n('en');
const tr = createI18n('tr');
const w = (code: string, message: string): Warning => ({ severity: 'warning', code, message, object: null, position: null });

describe('engine warning codes have Turkish texts', () => {
  const codes = engineCodes();

  it('reads the codes from the engine sources', () => {
    // the patterns still match the engine's way of writing warnings
    for (const known of ['hoop_too_small', 'outside_hoop', 'lace_island', 'lace_one_direction', 'hooping_empty', 'hooping_uncovered', 'hooping_marks_on_design', 'web_stitch_limit']) {
      expect(codes.has(known), known).toBe(true);
    }
    expect(codes.size).toBeGreaterThanOrEqual(26);
  });

  it('every code has an English and a Turkish text, and the Turkish one is translated', () => {
    const missing: string[] = [];
    for (const [code, file] of codes) {
      const key = `warnings.codes.${code}`;
      if (!en.exists(key) || !tr.exists(key)) {
        missing.push(`${code} (${file})`);
        continue;
      }
      expect(tr.t(key), code).not.toBe(en.t(key));
      expect(tr.t(key), code).not.toMatch(/\{\{/);
    }
    expect(missing, 'warning codes without a text in i18n/en.ts + tr.ts (warnings.codes)').toEqual([]);
  });

  it('codes with values in their message have detail texts in both languages', () => {
    for (const code of Object.keys(WARNING_ARGS)) {
      expect(codes.has(code), `${code} is still an engine warning`).toBe(true);
      expect(en.exists(`warnings.detail.${code}`), code).toBe(true);
      expect(tr.exists(`warnings.detail.${code}`), code).toBe(true);
    }
  });

  it('Turkish texts keep the hooping names and counts of the engine messages', () => {
    const t = tr.t;
    expect(warningText(t, 'tr', w('hooping_empty', 'Hooping "Sol taraf" sews nothing.'))).toBe('“Sol taraf” kasnaklaması hiçbir şey dikmiyor.');
    // an unnamed hooping: the summary (never “” in the text); a numbered one reads "Kasnaklama 2"
    expect(warningText(t, 'tr', w('hooping_empty', 'Hooping "" sews nothing.'))).toBe('Bir kasnaklama hiçbir şey dikmiyor.');
    expect(warningText(t, 'tr', w('hooping_empty', 'Hooping 2 sews nothing.'))).toBe('Kasnaklama 2 hiçbir şey dikmiyor.');
    expect(warningText(t, 'tr', w('hooping_no_marks', 'Hooping "Sağ" does not overlap an earlier hooping enough for registration marks.'))).toBe('“Sağ” kasnaklaması, hizalama işaretleri için önceki bir kasnaklamayla yeterince bindirmiyor.');
    expect(warningText(t, 'tr', w('hooping_split', '3 object(s) are split between hoopings with 1.5 mm overlap.'))).toBe('3 nesne kasnaklamalar arasında 1,5 mm bindirmeyle bölünüyor.');
    expect(warningText(t, 'tr', w('hooping_uncovered', '12 needle drops lie outside every hooping; add or move a hooping.'))).toMatch(/^12 iğne batışı/);
    expect(warningText(t, 'tr', w('hooping_marks_on_design', 'The registration marks between hoopings 1 and 2 lie on the design (no bare fabric in the overlap).'))).toMatch(/^1\. ve 2\. kasnaklama/);
    expect(warningText(t, 'tr', w('hooping_layer_order', 'A part of "Leaf" in hooping 2 lies under stitching of an earlier part sewn later.'))).toMatch(/^2\. kasnaklamadaki “Leaf”/);
    expect(warningText(t, 'tr', w('hooping_layer_order', '"Leaf" is sewn in hooping 1 but lies on stitching of a later hooping.'))).toMatch(/^1\. kasnaklamadaki “Leaf”/);
    expect(warningText(t, 'tr', w('web_stitch_limit', 'This design has 61,234 stitches; Kasnak Web edits designs with up to 50,000. You can view…'))).toMatch(/61\.234 dikiş.*50\.000/);
    // a message worded differently: the summary, never English and never a raw placeholder
    const other = warningText(t, 'tr', w('hooping_empty', 'Something else entirely.'));
    expect(other).toBe('Bir kasnaklama hiçbir şey dikmiyor.');
    // English keeps the engine's own message
    expect(warningText(en.t, 'en', w('hooping_empty', 'Hooping "H2" sews nothing.'))).toBe('Hooping "H2" sews nothing.');
    // named or unnamed objects, the gap and the limit are read out of the message
    const gap = (a: string, b: string) => w('gap_too_narrow', `${a} is only 0.45 mm from ${b}; cloth narrower than 0.8 mm between stitched areas closes up when the stitches pull in. Move them apart or let them overlap.`);
    expect(warningText(t, 'tr', gap('"Leaf"', '"Stem"'))).toMatch(/^İki dikişli alan arasında yalnızca 0,45 mm var; .*0,8 mm’den dar/);
    expect(warningText(t, 'tr', gap('Fill object', 'Satin object'))).toMatch(/yalnızca 0,45 mm/);
  });

  it('the beta languages read the numbers in their own format too', async () => {
    const de = createI18n('en');
    await de.changeLanguage('de');
    expect(warningText(de.t, 'de', w('hooping_split', '3 object(s) are split between hoopings with 1.5 mm overlap.'))).toMatch(/\b3\b.*1,5 mm/);
    const fr = createI18n('en');
    await fr.changeLanguage('fr');
    expect(warningText(fr.t, 'fr', w('web_stitch_limit', 'This design has 61,234 stitches; Kasnak Web edits designs with up to 50,000. You can view…'))).toMatch(/61\s234.*50\s000/);
  });

  it('the roster export refusals are shown in the interface language', () => {
    const c = { t: tr.t } as Parameters<typeof rosterRefusal>[0];
    const engineRefusals = [
      'invalid input: the design has no roster rows to export',
      'invalid input: no text object is a placeholder for a roster column: mark a text as a roster field first',
      'invalid input: the roster rows have no stitches',
    ];
    expect(engineRefusals.map((m) => rosterRefusal(c, m))).toEqual([
      'listede dışa aktarılacak isim yok',
      'henüz hiçbir yazı listenin bir alanı değil: önce bir yazı için sütun seçin',
      'isimler hiç dikiş oluşturmuyor',
    ]);
    // the engine still words them this way (crates/kasnak-engine/src/roster.rs)
    const roster = Object.entries(engineSources).find(([f]) => /kasnak-engine[\\/]src[\\/]roster\.rs$/.test(f))?.[1] ?? '';
    for (const [re] of ROSTER_REFUSALS) expect(re.test(roster), String(re)).toBe(true);
  });
});
