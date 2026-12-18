// ui-lettering (K4) fakes for the mock engine: lettering with per-letter adjustments, borders,
// shadows, alternating colours, vertical text and letter order (D-54), envelopes on any object,
// font facts, font conversion, text to objects and roster export (D-55, D-56). Simplified stand-ins
// for UI work only — the layout follows the same model as lettering/layout.ts (kasnak-text's
// placement), so on-canvas handles sit on the mock's letters.

import type { Command, Design, FontInfo, FontRef, Format, GlyphPlacement, KObject, NamedFile, Point, Polyline, TextSpec } from '@kasnak/engine-api'; // ui-k45: GlyphPlacement
import { defaultSatin, newObject } from '@kasnak/engine-api';
import { applyAffine, boundsOfPoints, IDENTITY_AFFINE } from '../lib/geometry';
import { densify, shapeBox, warpPoint, warpPolylines } from '../lettering/envelope';
import { letterAngle, letterBase, letterPoint, textShapeBox, type LetterGeom } from '../lettering/layout'; // ui-k45: letterAngle, letterBase
import { isInked, letterSewingOrder, letterThread, letters as letterRefs, overrideOf } from '../lettering/glyphs';
import { cellText } from '../lettering/roster';
import { FALLBACK_CHARS } from '../lettering/fonts';
import { CAP_HEIGHT, GLYPH_ADVANCE, GLYPH_WIDTH, SPACE_ADVANCE, glyphStrokes } from './mockFont';
import { strokeRing, unionAll } from './mockGeometry';

export interface MockGlyph {
  geom: LetterGeom;
  /** Strokes in the straight layout (text-local, before the letter's override). */
  strokes: Point[][];
}

/** Script fonts lean in the mock so font previews differ. */
const slantOf = (font: FontRef) => (font.source === 'builtin' && /script/.test(font.name) ? 0.28 : font.source === 'system' && font.italic ? 0.2 : 0);

/** Glyphs of a text in the straight layout (kasnak-text pen positions; ink centred in its advance). */
export function mockTextGlyphs(s: TextSpec): MockGlyph[] {
  const scale = s.height_mm / CAP_HEIGHT;
  const slant = slantOf(s.font);
  const out: MockGlyph[] = [];
  const lines = s.text.split('\n').map((l) => Array.from(l));
  let index = 0;
  lines.forEach((chars, li) => {
    const adv = chars.map((ch) => (glyphStrokes(ch) ? GLYPH_ADVANCE : SPACE_ADVANCE) * scale);
    if (s.vertical) {
      const x0 = li * s.height_mm * s.line_spacing;
      let y = 0;
      chars.forEach((ch, k) => {
        const g = glyphStrokes(ch);
        if (g) {
          const strokes = g.map((st) => st.map((p) => ({ x: x0 + (p.x - GLYPH_WIDTH / 2) * scale - (p.y - CAP_HEIGHT) * scale * slant, y: y + p.y * scale })));
          out.push({ geom: { index: index + k, ch, line: li, box: boundsOfPoints(strokes.flat())! }, strokes });
        }
        y += s.height_mm * 1.25 + s.letter_spacing;
      });
    } else {
      const pens: number[] = [];
      let x = 0;
      adv.forEach((a, k) => {
        pens.push(x);
        x += a + (k + 1 < adv.length ? s.letter_spacing : 0);
      });
      const start = s.align === 'left' ? 0 : s.align === 'center' ? -x / 2 : -x;
      const d = li * s.height_mm * s.line_spacing;
      chars.forEach((ch, k) => {
        const g = glyphStrokes(ch);
        if (!g) return;
        const left = start + pens[k] + ((GLYPH_ADVANCE - GLYPH_WIDTH) / 2) * scale;
        const strokes = g.map((st) => st.map((p) => ({ x: left + p.x * scale - (p.y - CAP_HEIGHT) * scale * slant, y: d + (p.y - CAP_HEIGHT) * scale })));
        out.push({ geom: { index: index + k, ch, line: li, box: boundsOfPoints(strokes.flat())! }, strokes });
      });
    }
    index += chars.length;
  });
  return out;
}

/** Letter strokes in shape coordinates: overrides, baseline, envelope (no transform), with their letter index. */
export function mockLetterStrokes(o: KObject): { index: number; strokes: Point[][] }[] {
  if (o.shape.type !== 'text') return [];
  const s = o.shape;
  const glyphs = mockTextGlyphs(s);
  const placed = glyphs.map((g) => {
    const ov = overrideOf(s, g.geom.index);
    const bend = s.baseline.type !== 'straight' && !s.vertical;
    return { index: g.geom.index, strokes: g.strokes.map((st) => (bend || ov.rotation_deg ? densify(st, false, 0.6) : st).map((q) => letterPoint(s, g.geom, ov, q))) };
  });
  if (!o.envelope) return placed;
  const box = textShapeBox(s, glyphs.map((g) => g.geom));
  if (!box) return placed;
  const env = o.envelope;
  return placed.map((p) => ({ index: p.index, strokes: p.strokes.map((st) => densify(st, false, 0.5).map((q) => warpPoint(env, box, q))) }));
}

/** World strokes of a text object (every letter). */
export function mockTextStrokes(o: KObject): Point[][] {
  const m = o.transform ?? IDENTITY_AFFINE;
  return mockLetterStrokes(o).flatMap((l) => l.strokes.map((st) => st.map((p) => applyAffine(m, p))));
}

/** Path / column outlines warped by the object's envelope (shape coordinates). */
export function envelopeLines(o: KObject, lines: Polyline[]): Polyline[] {
  if (!o.envelope || o.shape.type === 'text') return lines;
  const box = shapeBox(o);
  return box ? warpPolylines(o.envelope, box, lines, 0.5) : lines;
}

export interface MockStitchHelpers {
  zigzag(points: Point[], width: number, spacing: number, closed: boolean, angleDeg?: number | null): Point[];
  resample(points: Point[], step: number, closed: boolean): Point[];
}

/** Sewing parts of a text: shadow, letters (letter order, grouped by thread), border. */
export function mockTextParts(o: KObject, h: MockStitchHelpers): { thread: number; runs: Point[][] }[] {
  if (o.shape.type !== 'text') return [];
  const s = o.shape;
  const m = o.transform ?? IDENTITY_AFFINE;
  const world = (st: Point[]) => st.map((p) => applyAffine(m, p));
  const glyph = s.glyph_stitch === 'auto' ? (s.height_mm < 5 ? 'run' : 'satin') : s.glyph_stitch;
  const width = Math.max(0.6, s.height_mm * 0.11 * s.weight);
  // ui-k45 (D-64): 'outline' (hollow letters) sews like Run until the text team's stitch lands
  const sew = (st: Point[]) => (glyph === 'run' || glyph === 'outline' ? h.resample(st, 2, false) : h.zigzag(st, width, 0.45, false, s.angle_deg ?? null));
  const letters = mockLetterStrokes(o);
  const byIndex = new Map(letters.map((l) => [l.index, l]));
  const parts: { thread: number; runs: Point[][] }[] = [];
  const push = (thread: number, runs: Point[][]) => {
    const last = parts[parts.length - 1];
    if (last && last.thread === thread) last.runs.push(...runs);
    else parts.push({ thread, runs });
  };
  if (s.shadow) {
    const off = s.shadow.offset;
    const runs = letters.flatMap((l) => l.strokes.map((st) => world(st.map((p) => ({ x: p.x + off.x, y: p.y + off.y })))));
    push(s.shadow.thread ?? o.thread, runs.map((r) => (s.shadow!.stitch === 'run' ? h.resample(r, 2, false) : h.zigzag(r, width, 0.5, false))));
  }
  for (const i of letterSewingOrder(s)) {
    const l = byIndex.get(i);
    if (!l) continue;
    push(letterThread(s, i, o.thread), l.strokes.map((st) => sew(world(st))));
  }
  if (s.border) {
    const b = s.border;
    const rings = unionAll(letters.flatMap((l) => l.strokes).map((st) => [strokeRing(world(st), width / 2 + Math.max(0.2, b.offset))]));
    const runs = rings.map((r) => (b.stitch === 'satin' ? h.zigzag(r, Math.max(0.5, b.width), 0.42, true) : b.stitch === 'bean' ? (() => {
      const run = h.resample(r, 2, true);
      return [...run, ...run.slice().reverse(), ...run];
    })() : h.resample(r, 2, true)));
    push(b.thread ?? o.thread, runs);
  }
  return parts;
}

// ----- fonts -----------------------------------------------------------------------------------

/** Characters the mock font draws. */
export function mockFontChars(): string[] {
  return FALLBACK_CHARS.filter((ch) => !!glyphStrokes(ch));
}

const BUILTIN_RANGES: Record<string, [number, number]> = {
  'kasnak-sans': [5, 60],
  'kasnak-script': [8, 80],
  'kasnak-serif': [7, 70],
  'kasnak-block': [10, 120],
  'kasnak-small': [3, 10],
};

interface MockKasfont {
  format: 'kasfont';
  name: string;
  min_height_mm: number;
  max_height_mm: number;
  chars: string[];
}

function readKasfont(bytes: Uint8Array | undefined): MockKasfont | null {
  if (!bytes) return null;
  try {
    const j = JSON.parse(new TextDecoder().decode(bytes)) as MockKasfont;
    return j.format === 'kasfont' ? j : null;
  } catch {
    return null;
  }
}

export function mockFontInfo(font: FontRef, assets: Map<string, Uint8Array>): FontInfo {
  const own: Record<string, string> = {
    'kasnak-chinese-simplified': '爱山',
    'kasnak-chinese-traditional': '愛山',
    'kasnak-japanese': '愛山繍さくら',
    'kasnak-korean': '사랑',
    'kasnak-sans': 'Привет',
    'kasnak-serif': 'ПриветΕλάδα',
    'kasnak-arabic': 'شكرا',
    'kasnak-hebrew': 'שלום',
    'kasnak-thai': 'สวัสดี',
    'kasnak-hindi': 'नमस्ते',
  };
  const chars = [...mockFontChars(), ...((font.source === 'builtin' && own[font.name]) || '')];
  if (font.source === 'builtin') {
    const r = BUILTIN_RANGES[font.name] ?? (own[font.name] ? [13, 75] : undefined);
    if (!r) throw new Error(`unknown built-in font ${font.name}`);
    return { name: font.name, min_height_mm: r[0], max_height_mm: r[1], chars, kind: 'stroke', license: 'AGPL-3.0-or-later (Kasnak original)' };
  }
  if (font.source === 'system') return { name: font.family, min_height_mm: 7, max_height_mm: 100, chars, kind: 'outline', license: null };
  const k = readKasfont(assets.get(font.asset));
  if (!k) throw new Error(`unknown embedded font ${font.asset}`);
  return { name: k.name, min_height_mm: k.min_height_mm, max_height_mm: k.max_height_mm, chars: k.chars, kind: 'outline', license: null };
}

/** "Convert" a TrueType / OpenType file (only its signature is checked) into a mock `.kasfont`. */
export function mockConvertFont(fileName: string, bytes: Uint8Array): { kasfont: Uint8Array; name: string; notes: string[] } {
  const sig = String.fromCharCode(...bytes.subarray(0, 4));
  const ok = (bytes[0] === 0 && bytes[1] === 1 && bytes[2] === 0 && bytes[3] === 0) || sig === 'OTTO' || sig === 'true' || sig === 'ttcf';
  if (!ok) throw new Error('This file is not a TrueType or OpenType font.');
  const name = fileName.replace(/\.[^.]+$/, '').replace(/[-_]+/g, ' ').trim() || 'My font';
  const chars = mockFontChars();
  const font: MockKasfont = { format: 'kasfont', name, min_height_mm: 6, max_height_mm: 60, chars };
  return {
    kasfont: new TextEncoder().encode(JSON.stringify(font)),
    name,
    notes: ['Closed 3 tiny gaps in the outlines.', `Made satin columns for ${Math.round(chars.length * 0.6)} glyphs, fills for the rest.`, 'Skipped 2 glyphs without outlines (U+0000, U+00AD).'],
  };
}

// ----- text to objects (LT-18) ----------------------------------------------------------------------

/** The commands replacing a text by its letters (+ shadow / border) as ordinary objects. */
export function mockTextToObjects(d: Design, id: string, h: MockStitchHelpers): Command {
  const i = d.objects.findIndex((x) => x.id === id);
  const o = d.objects[i];
  if (!o || o.shape.type !== 'text') throw new Error('not a text object');
  const s = o.shape;
  const width = Math.max(0.6, s.height_mm * 0.11 * s.weight);
  const glyph = s.glyph_stitch === 'auto' ? (s.height_mm < 5 ? 'run' : 'satin') : s.glyph_stitch;
  const refs = new Map(letterRefs(s.text).map((l) => [l.index, l.ch]));
  const objs: KObject[] = [];
  for (const l of mockLetterStrokes(o)) {
    const path = { subpaths: l.strokes.map((st) => ({ closed: false, nodes: st.map((p) => ({ p, kind: 'corner' as const })) })) };
    // ui-k45 (D-64): an 'outline' letter becomes a Run object like 'run'
    const stitch: KObject['stitch'] = glyph === 'run' || glyph === 'outline' ? { type: 'run', length: 2, repeats: 1 } : { type: 'satin', ...defaultSatin(), width, angle_deg: s.angle_deg ?? null };
    const n = newObject({ type: 'path', path }, stitch, letterThread(s, l.index, o.thread), refs.get(l.index) ?? '?');
    if (o.transform) n.transform = [...o.transform];
    objs.push(n);
  }
  void h;
  const cmds: Command[] = [{ type: 'remove_objects', ids: [id] }];
  objs.forEach((n, k) => cmds.push({ type: 'add_object', object: n, index: i + k }));
  return { type: 'batch', commands: cmds, label: 'Convert text to objects' };
}

// ----- roster export (LT-22) -------------------------------------------------------------------------

export function mockRosterFiles(d: Design, format: Format, combined: boolean, stitchCount: (d: Design) => number): NamedFile[] {
  const r = d.roster;
  const fields = d.objects.filter((o) => o.shape.type === 'text' && o.shape.placeholder);
  if (!r || !r.rows.length) throw new Error('The design has no name list.');
  if (!fields.length) throw new Error('No text is marked as a name field.');
  const stem = (d.meta.name || 'Design').replace(/[\\/:*?"<>|]/g, '');
  const rowDesign = (row: number): Design => ({
    ...d,
    objects: d.objects.map((o) => (o.shape.type === 'text' && o.shape.placeholder ? { ...o, shape: { ...o.shape, text: cellText(r, row, o.shape.placeholder, o.shape.text) } } : o)),
  });
  const valueOf = (row: number) => fields.map((o) => (o.shape.type === 'text' ? cellText(r, row, o.shape.placeholder!, o.shape.text) : '')).join(' ');
  const enc = (text: string) => new TextEncoder().encode(text);
  if (combined) {
    const total = r.rows.reduce((sum, _, row) => sum + stitchCount(rowDesign(row)), 0);
    return [{ name: `${stem} - names.${format}`, bytes: enc(`MOCK ${format.toUpperCase()} combined ${r.rows.length} rows, ${r.rows.length - 1} stops, ${total} stitches: ${r.rows.map((_, row) => valueOf(row)).join(' | ')}`) }];
  }
  return r.rows.map((_, row) => ({ name: `${stem} - ${valueOf(row) || row + 1}.${format}`, bytes: enc(`MOCK ${format.toUpperCase()} ${valueOf(row)} ${stitchCount(rowDesign(row))}`) }));
}

/** Is a character drawn by the mock font? (exported for tests) */
export const mockHasGlyph = (ch: string) => isInked(ch) && !!glyphStrokes(ch);

// ----- ui-k45 (glyphLayout / hooping preview): letter placements (LT-10) -----------------------------

/**
 * `glyphLayout(id)` of the mock: one placement per letter that sews something, in reading order,
 * in design mm — the same model the mock draws with (ink-box centre = rotation pivot, baseline
 * centre = scale pivot), the envelope and the transform applied; angle and box measured through
 * that mapping at the baseline centre like the engine (0.1 mm probes).
 */
export function mockGlyphLayout(o: KObject): GlyphPlacement[] {
  if (o.shape.type !== 'text') throw new Error('glyph layout needs a text object');
  const s = o.shape;
  const glyphs = mockTextGlyphs(s);
  const m = o.transform ?? IDENTITY_AFFINE;
  const env = o.envelope;
  const box = env ? textShapeBox(s, glyphs.map((g) => g.geom)) : null;
  const place = (p: Point) => applyAffine(m, env && box ? warpPoint(env, box, p) : p);
  const step = 0.1;
  return glyphs.map(({ geom: g }) => {
    const ov = overrideOf(s, g.index);
    const c = { x: (g.box.min.x + g.box.max.x) / 2, y: (g.box.min.y + g.box.max.y) / 2 };
    const b = letterBase(s, g);
    const baseLocal = letterPoint(s, g, ov, b);
    const base = place(baseLocal);
    const a = ((letterAngle(s, g) + ov.rotation_deg) * Math.PI) / 180;
    const along = place({ x: baseLocal.x + Math.cos(a) * step, y: baseLocal.y + Math.sin(a) * step });
    const across = place({ x: baseLocal.x - Math.sin(a) * step, y: baseLocal.y + Math.cos(a) * step });
    const ax = { x: along.x - base.x, y: along.y - base.y };
    const sx = Math.hypot(ax.x, ax.y) / step || 1;
    const sy = Math.hypot(across.x - base.x, across.y - base.y) / step || 1;
    const k = ov.scale;
    return {
      index: g.index,
      centre: place(letterPoint(s, g, ov, c)),
      base,
      angle_deg: (Math.atan2(ax.y, ax.x) * 180) / Math.PI,
      // Ink box in the letter's frame (origin = base, after the size), stretched like the engine's.
      box: { min: { x: (g.box.min.x - b.x) * k * sx, y: (g.box.min.y - b.y) * k * sy }, max: { x: (g.box.max.x - b.x) * k * sx, y: (g.box.max.y - b.y) * k * sy } },
    };
  });
}
