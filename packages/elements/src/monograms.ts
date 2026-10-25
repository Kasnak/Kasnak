// Monogram layouts (LT-20, D-57): initials as separate, editable text objects in Kasnak's own
// built-in fonts (no monogram font is copied), arranged by original layout rules, plus optional
// ornaments and a fitted frame. The circle layout warps each letter with an envelope (D-54) so
// the three letters together fill a circle — the classic look without a special font.
//
// Pure: letter sizes come from `MonogramDeps.box` (the UI measures them with the engine), with a
// rough estimate as fallback.

import { defaultLocks, defaultStitch, defaultTextSpec, newId, type Affine, type Envelope, type FontRef, type KObject, type Point, type Rect, type Thread } from '@kasnak/engine-api';
import { bakeAffine, boxToRect, multiply, objectsBox, translate } from './kit/objects';
import { boxOf, r3, type Box } from './kit/vec';
import { getFrame } from './frames';
import type { BuiltMonogram, ElementDef, LetterBox, MonogramInput, MonogramLayoutDef, MonogramLayoutId } from './types';

export const MONOGRAM_LAYOUTS: MonogramLayoutDef[] = [
  {
    id: 'classic',
    name: { en: 'Classic three letters', tr: 'Klasik üç harf' },
    hint: { en: 'First · LAST · middle initial — the middle letter is larger.', tr: 'Ad · SOYAD · ikinci ad baş harfi — ortadaki harf daha büyük.' },
    tags: ['classic', 'three', 'initials', 'traditional', 'klasik', 'üç', 'baş harf', 'geleneksel'],
    letters: { min: 1, max: 3 },
    sample: 'AKY',
    fonts: ['kasnak-serif', 'kasnak-slab', 'kasnak-sans'],
    frame: null,
    ornament: 'kasnak.flourish',
  },
  {
    id: 'stacked',
    name: { en: 'Stacked', tr: 'Üst üste' },
    hint: { en: 'A large initial with two small letters stacked beside it.', tr: 'Büyük bir harf ve yanında üst üste iki küçük harf.' },
    tags: ['stacked', 'block', 'modern', 'üst üste', 'blok', 'modern'],
    letters: { min: 1, max: 3 },
    sample: 'MAE',
    fonts: ['kasnak-slab', 'kasnak-serif', 'kasnak-block', 'kasnak-sans'],
    frame: 'rounded-badge',
    ornament: null,
  },
  {
    id: 'circle',
    name: { en: 'Circle', tr: 'Daire' },
    hint: { en: 'Three letters shaped together into a circle.', tr: 'Birlikte bir daire oluşturan üç harf.' },
    tags: ['circle', 'round', 'circular', 'daire', 'yuvarlak'],
    letters: { min: 1, max: 3 },
    sample: 'SEB',
    fonts: ['kasnak-geometric', 'kasnak-block', 'kasnak-slab', 'kasnak-sans'],
    frame: 'double-ring',
    ornament: null,
  },
  {
    id: 'single',
    name: { en: 'Framed initial', tr: 'Çerçeveli harf' },
    hint: { en: 'One initial in a frame or wreath.', tr: 'Çerçeve ya da çelenk içinde tek harf.' },
    tags: ['single', 'initial', 'framed', 'letter', 'tek', 'harf', 'çerçeveli'],
    letters: { min: 1, max: 1 },
    sample: 'D',
    fonts: ['kasnak-script', 'kasnak-serif', 'kasnak-sans'],
    frame: null,
    ornament: 'kasnak.laurel-wreath',
  },
  {
    id: 'interlocked',
    name: { en: 'Interlocked', tr: 'İç içe' },
    hint: { en: 'Overlapping letters; hidden stitching under the front letter is removed.', tr: 'Üst üste binen harfler; öndeki harfin altında kalan dikiş kaldırılır.' },
    tags: ['interlocked', 'overlap', 'intertwined', 'wedding', 'iç içe', 'örgü', 'düğün'],
    letters: { min: 2, max: 3 },
    sample: 'JR',
    fonts: ['kasnak-script', 'kasnak-brush', 'kasnak-serif', 'kasnak-sans'],
    frame: 'diamond',
    ornament: null,
  },
  {
    id: 'couple',
    name: { en: 'Couple with heart', tr: 'Kalpli çift' },
    hint: { en: 'Two initials with a heart between them.', tr: 'Aralarında kalp olan iki baş harf.' },
    tags: ['couple', 'heart', 'wedding', 'love', 'pair', 'çift', 'kalp', 'düğün', 'aşk'],
    letters: { min: 1, max: 2 },
    sample: 'AE',
    fonts: ['kasnak-script', 'kasnak-serif', 'kasnak-sans'],
    frame: 'oval',
    ornament: null,
  },
];

export function getLayout(id: string): MonogramLayoutDef | undefined {
  return MONOGRAM_LAYOUTS.find((l) => l.id === id);
}

/** The first font of the layout's preference list the engine has (else the first font it has). */
export function layoutFont(layout: MonogramLayoutDef, builtin: readonly string[]): FontRef {
  const name = layout.fonts.find((f) => builtin.includes(f)) ?? builtin[0] ?? 'kasnak-sans';
  return { source: 'builtin', name };
}

// ----- letters --------------------------------------------------------------------------------------------

/** Rough ink box at 10 mm for a letter when the engine cannot measure it. */
export function estimateBox(font: FontRef, ch: string): LetterBox {
  const c = ch.toUpperCase();
  let w = /[IÍÌİ1]/.test(c) ? 0.32 : /[J]/.test(c) ? 0.5 : /[MW]/.test(c) ? 0.95 : /[ÆŒ]/.test(c) ? 1.1 : 0.72;
  const name = font.source === 'builtin' ? font.name : font.source === 'system' ? font.family : '';
  if (/script|brush|hand/i.test(name)) w *= 1.12;
  return { min: { x: -5 * w, y: -10 }, max: { x: 5 * w, y: 0 } };
}

export interface MonogramDeps {
  /** Ink box of `ch` in `font` at 10 mm capital height (text object without transform); null = estimate. */
  box(font: FontRef, ch: string): LetterBox | null;
  /** Ornament elements by id. */
  element(id: string): ElementDef | undefined;
  /** Id generator (default random UUIDs). */
  id?: () => string;
}

interface Placed {
  obj: KObject;
  box: Box;
  role: 'letters' | 'accent';
}

const W = (b: LetterBox) => Math.max(0.5, b.max.x - b.min.x);
const H = (b: LetterBox) => Math.max(0.5, b.max.y - b.min.y);

/** Interpolating cubic: y values at u = 0, ⅓, ⅔, 1 → control values. */
export function bezierThrough(y0: number, ya: number, yb: number, y3: number): [number, number, number, number] {
  const A = 27 * ya - 8 * y0 - y3;
  const B = 27 * yb - y0 - 8 * y3;
  return [y0, (2 * A - B) / 18, (2 * B - A) / 18, y3];
}

class LetterMaker {
  constructor(
    private deps: MonogramDeps,
    private id: () => string,
  ) {}

  box10(font: FontRef, ch: string): LetterBox {
    return this.deps.box(font, ch) ?? estimateBox(font, ch);
  }

  /** Natural size of `ch` at capital height `h`. */
  size(font: FontRef, ch: string, h: number): { w: number; h: number } {
    const b = this.box10(font, ch);
    return { w: (W(b) * h) / 10, h: (H(b) * h) / 10 };
  }

  /** Height at which `ch` is `w` wide. */
  heightForWidth(font: FontRef, ch: string, w: number): number {
    return (10 * w) / W(this.box10(font, ch));
  }

  /** A text object for `ch` with its ink box centred on `centre`. */
  make(ch: string, font: FontRef, h: number, centre: Point, role: Placed['role'], envelope?: Envelope): Placed {
    const b = this.box10(font, ch);
    const k = h / 10;
    const cx = ((b.min.x + b.max.x) / 2) * k;
    const cy = ((b.min.y + b.max.y) / 2) * k;
    const obj: KObject = {
      id: this.id(),
      name: ch,
      thread: 0,
      shape: { type: 'text', ...defaultTextSpec(), text: ch, font, height_mm: r3(h), align: 'center' },
      transform: [1, 0, 0, 1, r3(centre.x - cx), r3(centre.y - cy)],
      stitch: defaultStitch('satin'),
      underlay: { mode: 'auto' },
      locks: defaultLocks(),
      visible: true,
      locked: false,
    };
    if (envelope) obj.envelope = envelope;
    const w = W(b) * k;
    const hh = H(b) * k;
    return { obj, box: { minX: centre.x - w / 2, minY: centre.y - hh / 2, maxX: centre.x + w / 2, maxY: centre.y + hh / 2 }, role };
  }
}

/** Letters in a row, vertically centred on y = 0, gaps `gap` (negative = overlap), centred on x = 0. */
function row(m: LetterMaker, items: { ch: string; font: FontRef; h: number; role: Placed['role'] }[], gap: number | ((a: number, b: number) => number)): Placed[] {
  const sizes = items.map((it) => m.size(it.font, it.ch, it.h));
  const gaps = sizes.slice(1).map((s, i) => (typeof gap === 'number' ? gap : gap(sizes[i].w, s.w)));
  const total = sizes.reduce((a, s) => a + s.w, 0) + gaps.reduce((a, g) => a + g, 0);
  let x = -total / 2;
  return items.map((it, i) => {
    const cx = x + sizes[i].w / 2;
    x += sizes[i].w + (gaps[i] ?? 0);
    return m.make(it.ch, it.font, it.h, { x: cx, y: 0 }, it.role);
  });
}

function lettersOf(input: MonogramInput, max: number): string[] {
  return Array.from(input.letters.replace(/\s+/g, '')).slice(0, max);
}

function layoutLetters(input: MonogramInput, m: LetterMaker): { placed: Placed[]; points: Point[] } {
  const H0 = Math.max(4, input.height);
  const font = input.font;
  const side = input.sideFont ?? input.font;
  const gap = Math.max(1.2, 0.07 * H0);
  switch (input.layout) {
    case 'classic': {
      const ls = lettersOf(input, 3);
      const big = ls.length === 3 ? 1 : 0;
      const placed = row(
        m,
        ls.map((ch, i) => ({ ch, font: i === big ? font : side, h: i === big ? H0 : 0.62 * H0, role: i === big ? 'accent' : 'letters' })),
        gap,
      );
      return { placed, points: [] };
    }
    case 'stacked': {
      const ls = lettersOf(input, 3);
      if (!ls.length) return { placed: [], points: [] };
      const hs = 0.44 * H0;
      const bigSize = m.size(font, ls[0], H0);
      const small = ls.slice(1).map((ch) => ({ ch, ...m.size(side, ch, hs) }));
      const colW = Math.max(0, ...small.map((s) => s.w));
      const total = bigSize.w + (small.length ? gap + colW : 0);
      const bx = -total / 2 + bigSize.w / 2;
      const placed = [m.make(ls[0], font, H0, { x: bx, y: 0 }, 'accent')];
      const sx = -total / 2 + bigSize.w + gap + colW / 2;
      const vgap = 0.08 * H0;
      const stackH = small.reduce((a, s) => a + s.h, 0) + vgap * Math.max(0, small.length - 1);
      let y = -stackH / 2;
      for (const s of small) {
        placed.push(m.make(s.ch, side, hs, { x: sx, y: y + s.h / 2 }, 'letters'));
        y += s.h + vgap;
      }
      return { placed, points: [] };
    }
    case 'circle': {
      const ls = lettersOf(input, 3);
      const R = H0 / 2;
      const g = Math.max(0.8, 0.045 * H0);
      const edge = 0.96 * R;
      // slices of the circle: one letter = the whole circle, two = halves, three = side · middle · side
      let slices: [number, number][];
      if (ls.length === 1) slices = [[-edge, edge]];
      else if (ls.length === 2) slices = [[-edge, -g / 2], [g / 2, edge]];
      else {
        const wm = 0.9 * R;
        slices = [[-edge, -wm / 2 - g], [-wm / 2, wm / 2], [wm / 2 + g, edge]];
      }
      const yc = (x: number) => Math.sqrt(Math.max(0, R * R - x * x)) * 0.985;
      const placed = ls.map((ch, i) => {
        const [x0, x1] = slices[i];
        const wSlice = x1 - x0;
        const h = m.heightForWidth(font, ch, wSlice);
        const hb = m.size(font, ch, h).h;
        const xs = [0, 1 / 3, 2 / 3, 1].map((u) => x0 + wSlice * u);
        const top = bezierThrough(...(xs.map((x) => 0.5 - yc(x) / hb) as [number, number, number, number]));
        const bottom = bezierThrough(...(xs.map((x) => 0.5 + yc(x) / hb) as [number, number, number, number]));
        const q = (ys: number[]) => ys.map((y, k) => ({ x: r3(k / 3), y: r3(y) })) as [Point, Point, Point, Point];
        const env: Envelope = { top: q(top), bottom: q(bottom), preset: 'custom' };
        const role = ls.length === 3 ? (i === 1 ? 'accent' : 'letters') : 'accent';
        const p = m.make(ch, font, h, { x: (x0 + x1) / 2, y: 0 }, role, env);
        // the warped letter fills its slice of the circle
        p.box = { minX: x0, maxX: x1, minY: -Math.max(yc(x0), yc(x1), yc((x0 + x1) / 2)), maxY: Math.max(yc(x0), yc(x1), yc((x0 + x1) / 2)) };
        return p;
      });
      const points: Point[] = [];
      for (let k = 0; k < 48; k++) points.push({ x: R * Math.cos((k * Math.PI) / 24), y: R * Math.sin((k * Math.PI) / 24) });
      return { placed, points };
    }
    case 'single': {
      const ch = lettersOf(input, 1)[0];
      return { placed: ch ? [m.make(ch, font, H0, { x: 0, y: 0 }, 'accent')] : [], points: [] };
    }
    case 'interlocked': {
      const ls = lettersOf(input, 3);
      const placed = row(
        m,
        ls.map((ch) => ({ ch, font, h: H0, role: 'letters' as const })),
        (a, b) => -0.3 * Math.min(a, b),
      );
      const front = placed.length === 3 ? 1 : placed.length - 1;
      placed.forEach((p, i) => {
        if (i === front) p.role = 'accent';
        else p.obj.remove_overlaps = true;
      });
      // the front letter sews last
      if (placed.length > 1) placed.push(placed.splice(front, 1)[0]);
      return { placed, points: [] };
    }
    case 'couple': {
      const ls = lettersOf(input, 2);
      return { placed: row(m, ls.map((ch) => ({ ch, font, h: H0, role: 'letters' as const })), 0.62 * H0), points: [] };
    }
  }
}

// ----- ornaments and frame ------------------------------------------------------------------------------------

function unionBox(boxes: (Box | null)[]): Box | null {
  return boxOf(boxes.filter((b): b is Box => !!b).flatMap((b) => [{ x: b.minX, y: b.minY }, { x: b.maxX, y: b.maxY }]));
}

function corners(b: Box): Point[] {
  return [
    { x: b.minX, y: b.minY },
    { x: b.maxX, y: b.minY },
    { x: b.maxX, y: b.maxY },
    { x: b.minX, y: b.maxY },
  ];
}

const rotation = (deg: number): Affine => {
  const r = (deg * Math.PI) / 180;
  return [Math.cos(r), Math.sin(r), -Math.sin(r), Math.cos(r), 0, 0];
};
const scale = (k: number, sx = 1): Affine => [k * sx, 0, 0, k, 0, 0];

/** Copies of an element's objects placed by `m` (geometry baked), with fresh ids. */
export function placeElement(el: ElementDef, m: Affine, id: () => string = newId): KObject[] {
  return el.objects.map((o) => ({ ...bakeAffine(o, m), id: id() }));
}

function ornamentObjects(el: ElementDef, content: Box, H0: number, id: () => string): KObject[] {
  const cw = content.maxX - content.minX;
  const ch = content.maxY - content.minY;
  const cx = (content.minX + content.maxX) / 2;
  const cy = (content.minY + content.maxY) / 2;
  const gap = Math.max(1.5, 0.1 * H0);
  const clamp = (k: number) => Math.max(0.3, Math.min(3, k));
  switch (el.role) {
    case 'around': {
      const inner = el.inner ?? { width: el.size.width * 0.6, height: el.size.height * 0.6, dy: 0 };
      const k = clamp(Math.max((cw + 3) / inner.width, (ch + 3) / inner.height));
      return placeElement(el, multiply(translate(cx, cy - (inner.dy ?? 0) * k), scale(k)), id);
    }
    case 'below': {
      const k = clamp((cw * 1.05) / el.size.width);
      return placeElement(el, multiply(translate(cx, content.maxY + gap + (el.size.height * k) / 2), scale(k)), id);
    }
    case 'above': {
      const k = clamp((cw * 0.5) / el.size.width);
      return placeElement(el, multiply(translate(cx, content.minY - gap - (el.size.height * k) / 2), scale(k)), id);
    }
    case 'sides': {
      // turned upright along each side; the right one mirrored
      const k = clamp((ch * 1.15) / el.size.width);
      const half = (el.size.height * k) / 2;
      const left = placeElement(el, multiply(translate(content.minX - gap - half, cy), multiply(rotation(-90), scale(k))), id);
      const right = placeElement(el, multiply(translate(content.maxX + gap + half, cy), multiply(scale(1, -1), multiply(rotation(-90), scale(k)))), id);
      return [...left, ...right];
    }
    default: {
      const k = clamp((cw * 0.6) / el.size.width);
      return placeElement(el, multiply(translate(cx, content.maxY + gap + (el.size.height * k) / 2), scale(k)), id);
    }
  }
}

const sameThread = (a: Thread, b: Thread) => a.color.toLowerCase() === b.color.toLowerCase() && a.name === b.name && (a.brand ?? '') === (b.brand ?? '') && (a.code ?? '') === (b.code ?? '');

/**
 * Build a monogram: letter text objects, ornament and frame objects (in sewing order, grouped by
 * thread where nothing overlaps) and the threads they use. Returns no objects for no letters.
 */
export function buildMonogram(input: MonogramInput, deps: MonogramDeps): BuiltMonogram {
  const id = deps.id ?? newId;
  const m = new LetterMaker(deps, id);
  const H0 = Math.max(4, input.height);
  const { placed, points } = layoutLetters(input, m);
  if (!placed.length) return { objects: [], threads: [], bounds: { min: { x: 0, y: 0 }, max: { x: 0, y: 0 } }, letterIds: [] };

  const threads: Thread[] = [];
  const threadIndex = (t: Thread) => {
    let i = threads.findIndex((x) => sameThread(x, t));
    if (i < 0) {
      threads.push({ ...t });
      i = threads.length - 1;
    }
    return i;
  };
  type Item = { obj: KObject; part: 'ornament' | 'letter' | 'frame' };
  const items: Item[] = [];

  const letterBox = unionBox(placed.map((p) => p.box))!;
  // ornament (couple: the heart between the letters comes first)
  if (input.layout === 'couple' && placed.length === 2) {
    const heart = deps.element('kasnak.heart');
    if (heart) {
      const mid = (placed[0].box.maxX + placed[1].box.minX) / 2;
      const k = (0.42 * H0) / heart.size.width;
      for (const o of placeElement(heart, multiply(translate(mid, 0), scale(k)), id)) {
        items.push({ obj: { ...o, thread: threadIndex(input.colours.ornament ?? heart.threads[o.thread]) }, part: 'ornament' });
      }
    }
  }
  const el = input.ornament ? deps.element(input.ornament) : undefined;
  if (el && el.objects.length) {
    for (const o of ornamentObjects(el, letterBox, H0, id)) {
      items.push({ obj: { ...o, thread: threadIndex(input.colours.ornament ?? el.threads[o.thread]) }, part: 'ornament' });
    }
  }
  for (const p of placed) items.push({ obj: { ...p.obj, thread: threadIndex(p.role === 'accent' ? input.colours.accent : input.colours.letters) }, part: 'letter' });

  const fr = input.frame ? getFrame(input.frame) : undefined;
  if (fr) {
    const ornBox = objectsBox(items.filter((i) => i.part === 'ornament').map((i) => i.obj));
    const all = unionBox([letterBox, ornBox])!;
    const pts = [...(points.length && !ornBox ? points : corners(letterBox)), ...(ornBox ? items.filter((i) => i.part === 'ornament').flatMap((i) => corners(objectsBox([i.obj]) ?? letterBox)) : [])];
    const built = fr.build({
      width: all.maxX - all.minX,
      height: all.maxY - all.minY,
      centre: { x: (all.minX + all.maxX) / 2, y: (all.minY + all.maxY) / 2 },
      margin: input.frameMargin ?? fr.margin,
      border: input.frameBorder ?? fr.border,
      stitch: input.frameStitch ?? 'satin',
      points: pts,
      thread: input.colours.frame,
    });
    for (const o of built.objects) items.push({ obj: { ...o, id: id(), thread: threadIndex(input.colours.frame) }, part: 'frame' });
  }

  // Sewing order: ornament · letters · frame; nothing overlaps (frames keep a margin), so objects of
  // one thread are sewn together (fewer colour changes) — except interlocked letters, whose order
  // is their layering.
  let ordered = items;
  if (input.layout !== 'interlocked') {
    const firstUse: number[] = [];
    items.forEach((it) => {
      if (!firstUse.includes(it.obj.thread)) firstUse.push(it.obj.thread);
    });
    ordered = firstUse.flatMap((t) => items.filter((it) => it.obj.thread === t));
  }
  // threads in sewing order
  const order: number[] = [];
  for (const it of ordered) if (!order.includes(it.obj.thread)) order.push(it.obj.thread);
  const objects = ordered.map((it) => ({ ...it.obj, thread: order.indexOf(it.obj.thread) }));
  const finalThreads = order.map((i) => threads[i]);

  // move everything to the requested centre
  const c = input.centre ?? { x: 0, y: 0 };
  const moved = c.x || c.y ? objects.map((o) => bakeAffine(o, translate(c.x, c.y))) : objects;
  const geo = objectsBox(moved);
  const letters = unionBox(placed.map((p) => ({ minX: p.box.minX + c.x, maxX: p.box.maxX + c.x, minY: p.box.minY + c.y, maxY: p.box.maxY + c.y })));
  const bounds: Rect = boxToRect(unionBox([geo, letters])!);
  return { objects: moved, threads: finalThreads, bounds, letterIds: placed.map((p) => p.obj.id) };
}

export type { MonogramLayoutId };
