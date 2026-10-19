// Measured letter layouts (LT-10, LT-11) and font previews of the user's text (LT-02), computed in
// the scratch document and cached.

import type { FontInfo, KObject, Polyline, TextSpec } from '@kasnak/engine-api';
import { defaultStitch, newObject } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { combineProbes, estimateLayout, layoutKey, probeSpacings, probeSpec, readProbe, type TextLayout } from './layout';
import { scratchAvailable, scratchOutlines, rememberFontBytes } from './scratch';
import { fontFromKey, loadFontInfo } from './fonts';
import { fromBase64 } from './state';

const layoutCache = new WeakMap<Controller, Map<string, Promise<TextLayout | null>>>();

function textObject(spec: TextSpec): KObject {
  return newObject({ type: 'text', ...spec }, defaultStitch('satin'), 0, 'probe');
}

/** Measure the straight layout of a text spec with two probes (null when it can't be matched). */
export async function probeLayout(c: Controller, spec: TextSpec, info?: FontInfo | null): Promise<TextLayout | null> {
  const sp = probeSpacings(spec.height_mm);
  const [la, lb] = await scratchOutlines(c, [textObject(probeSpec(spec, sp.a.ls, sp.a.lsp)), textObject(probeSpec(spec, sp.b.ls, sp.b.lsp))]);
  if (!la || !lb) return null;
  const chars = info?.chars?.length ? new Set(info.chars) : null;
  const has = chars ? (ch: string) => chars.has(ch) : undefined;
  let a = readProbe(spec, sp.a.lsp, la, has);
  let b = readProbe(spec, sp.b.lsp, lb, has);
  // An engine that draws something for unknown characters: try again counting every character.
  if ((!a || !b) && has) {
    a = readProbe(spec, sp.a.lsp, la);
    b = readProbe(spec, sp.b.lsp, lb);
  }
  if (!a || !b) return null;
  return { letters: combineProbes(spec, { ...sp.a, boxes: a }, { ...sp.b, boxes: b }), exact: true };
}

/**
 * The letter layout of a text object: measured (cached by everything that moves letters), or
 * estimated from its outlines when the engine has no scratch documents.
 */
export function measureLayout(c: Controller, o: KObject, outlines?: Polyline[]): Promise<TextLayout | null> {
  if (o.shape.type !== 'text') return Promise.resolve(null);
  const spec = o.shape;
  if (!scratchAvailable(c)) return Promise.resolve(outlines ? estimateLayout(o, outlines) : null);
  let m = layoutCache.get(c);
  if (!m) layoutCache.set(c, (m = new Map()));
  const key = `${c.engine.documentId ?? ''}|${layoutKey(spec)}`;
  let p = m.get(key);
  if (!p) {
    p = loadFontInfo(c.engine, spec.font)
      .then((info) => probeLayout(c, spec, info))
      .catch(() => null)
      .then((r) => r ?? (outlines ? estimateLayout(o, outlines) : null));
    m.set(key, p);
    if (m.size > 64) m.delete(m.keys().next().value!);
  }
  return p;
}

/** Text shown in font previews: the first line of the user's text (or a sample), ≤ 24 characters. */
export function previewText(text: string | null | undefined, fallback: string): string {
  const first = (text ?? '').split('\n').find((l) => l.trim())?.trim() ?? '';
  return (first || fallback).slice(0, 24);
}

/**
 * Outlines of `text` in each font (key → polylines, null = the engine could not draw it). My
 * fonts (`m:` keys) are previewed from their stored bytes.
 */
export async function fontPreviews(c: Controller, text: string, keys: string[]): Promise<Map<string, Polyline[] | null>> {
  const out = new Map<string, Polyline[] | null>();
  if (!scratchAvailable(c) || !keys.length) return out;
  const myFonts = c.store.getState().lettering.myFonts;
  const objs = keys.map((k) => {
    let font = fontFromKey(k);
    if (k.startsWith('m:')) {
      const mine = myFonts.find((f) => `m:${f.id}` === k);
      const asset = `my:${k.slice(2)}`;
      if (mine) rememberFontBytes(c, asset, fromBase64(mine.data));
      font = { source: 'embedded', asset };
    }
    return textObject({ ...probeSpec({ text, font, height_mm: 10, letter_spacing: 0, line_spacing: 1.3, baseline: { type: 'straight' }, align: 'left', glyph_stitch: 'auto', weight: 1, angle_deg: null }, 0, 1.3) });
  });
  try {
    const res = await scratchOutlines(c, objs);
    keys.forEach((k, i) => out.set(k, res[i]));
  } catch {
    /* no scratch: names only */
  }
  return out;
}
