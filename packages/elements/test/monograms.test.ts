import { describe, expect, it } from 'vitest';
import type { FontRef, KObject, Rect, TextSpec } from '@kasnak/engine-api';
import {
  MONOGRAM_LAYOUTS,
  THREADS,
  bezierThrough,
  buildMonogram,
  estimateBox,
  getElement,
  getLayout,
  layoutFont,
  objectsBox,
  plainThread,
  type MonogramInput,
} from '../src/index';
import { stableUuid } from '../src/kit/ids';

const colours = { letters: plainThread(THREADS.navy), accent: plainThread(THREADS.wine), ornament: null, frame: plainThread(THREADS.gold) };
const serif: FontRef = { source: 'builtin', name: 'kasnak-serif' };

/** Fake measurement: every letter 7 mm wide at 10 mm, ink from the baseline up (M wider, I narrow). */
function box(_f: FontRef, ch: string): Rect {
  const w = ch === 'M' ? 9 : ch === 'I' ? 2.5 : 7;
  return { min: { x: -w / 2 + 0.3, y: -10 }, max: { x: w / 2 + 0.3, y: 0.2 } };
}

let n = 0;
const deps = { box, element: getElement, id: () => stableUuid(`m${n++}`) };

function input(patch: Partial<MonogramInput>): MonogramInput {
  return { layout: 'classic', letters: 'AKY', font: serif, height: 30, ornament: null, frame: null, colours, ...patch };
}

const letters = (objs: KObject[]) => objs.filter((o) => o.shape.type === 'text');
const spec = (o: KObject) => o.shape as { type: 'text' } & TextSpec;

/** Ink box of a letter object in design mm (from the fake measurement). */
function inkBox(o: KObject) {
  const s = spec(o);
  const b = box(s.font, s.text);
  const k = s.height_mm / 10;
  const t = o.transform!;
  return { minX: b.min.x * k + t[4], maxX: b.max.x * k + t[4], minY: b.min.y * k + t[5], maxY: b.max.y * k + t[5] };
}

describe('monogram layouts (LT-20)', () => {
  it('lists six layouts with names, hints, samples and font preferences', () => {
    expect(MONOGRAM_LAYOUTS).toHaveLength(6);
    for (const l of MONOGRAM_LAYOUTS) {
      expect(l.name.tr && l.hint.en && l.hint.tr).toBeTruthy();
      expect(Array.from(l.sample).length).toBeGreaterThanOrEqual(l.letters.min);
      expect(Array.from(l.sample).length).toBeLessThanOrEqual(l.letters.max);
      if (l.frame) expect(l.frame).toMatch(/^[a-z-]+$/);
      if (l.ornament) expect(getElement(l.ornament)).toBeTruthy();
    }
    expect(layoutFont(getLayout('circle')!, ['kasnak-sans', 'kasnak-block'])).toEqual({ source: 'builtin', name: 'kasnak-block' });
    expect(layoutFont(getLayout('circle')!, ['only-this'])).toEqual({ source: 'builtin', name: 'only-this' });
  });

  it('classic: one text object per letter, the middle one larger and in the accent colour, no overlaps, centred', () => {
    const m = buildMonogram(input({}), deps);
    const ls = letters(m.objects);
    expect(ls.map((o) => spec(o).text).sort()).toEqual(['A', 'K', 'Y']);
    const k = ls.find((o) => spec(o).text === 'K')!;
    const a = ls.find((o) => spec(o).text === 'A')!;
    expect(spec(k).height_mm).toBe(30);
    expect(spec(a).height_mm).toBeCloseTo(18.6, 1);
    expect(m.threads[k.thread]).toEqual(colours.accent);
    expect(m.threads[a.thread]).toEqual(colours.letters);
    const boxes = ['A', 'K', 'Y'].map((ch) => inkBox(ls.find((o) => spec(o).text === ch)!));
    expect(boxes[0].maxX).toBeLessThan(boxes[1].minX);
    expect(boxes[1].maxX).toBeLessThan(boxes[2].minX);
    // vertical centres aligned, the whole row centred on x = 0
    for (const b of boxes) expect((b.minY + b.maxY) / 2).toBeCloseTo(0, 5);
    expect((boxes[0].minX + boxes[2].maxX) / 2).toBeCloseTo(0, 5);
    expect(m.letterIds).toHaveLength(3);
    // text objects are ordinary editable lettering
    expect(spec(k).font).toEqual(serif);
    expect(k.stitch.type).toBe('satin');
  });

  it('stacked: a big letter and two small ones stacked to its right', () => {
    const m = buildMonogram(input({ layout: 'stacked', letters: 'MAE' }), deps);
    const [big, top, bottom] = ['M', 'A', 'E'].map((ch) => inkBox(letters(m.objects).find((o) => spec(o).text === ch)!));
    expect(top.minX).toBeGreaterThan(big.maxX);
    expect(top.maxY).toBeLessThan(bottom.minY);
    expect(big.maxY - big.minY).toBeGreaterThan(2 * (top.maxY - top.minY));
  });

  it('circle: letters warped by envelopes into slices of one circle', () => {
    const m = buildMonogram(input({ layout: 'circle', letters: 'SEB' }), deps);
    const ls = letters(m.objects);
    expect(ls).toHaveLength(3);
    for (const o of ls) {
      expect(o.envelope).toBeTruthy();
      const env = o.envelope!;
      expect(env.top[0].x).toBe(0);
      expect(env.top[3].x).toBe(1);
    }
    // middle letter's envelope bulges up and down (circle), side letters narrow towards the outside
    const mid = ls.find((o) => spec(o).text === 'E')!;
    expect(mid.envelope!.top[1].y).toBeLessThan(mid.envelope!.top[0].y);
    const left = ls.find((o) => spec(o).text === 'S')!;
    expect(left.envelope!.top[0].y).toBeGreaterThan(left.envelope!.top[3].y);
    // everything within the circle of diameter = height
    expect(m.bounds.max.x - m.bounds.min.x).toBeLessThanOrEqual(30.01);
  });

  it('interlocked: letters overlap, the front letter sews last, hidden stitching under it is removed', () => {
    const m = buildMonogram(input({ layout: 'interlocked', letters: 'JRK' }), deps);
    const ls = letters(m.objects);
    expect(spec(ls[ls.length - 1]).text).toBe('R');
    const [j, r] = ['J', 'R'].map((ch) => inkBox(ls.find((o) => spec(o).text === ch)!));
    expect(j.maxX).toBeGreaterThan(r.minX);
    expect(ls.filter((o) => o.remove_overlaps).map((o) => spec(o).text).sort()).toEqual(['J', 'K']);
    expect(m.threads[ls[ls.length - 1].thread]).toEqual(colours.accent);
  });

  it('couple: two letters with the heart element between them', () => {
    const m = buildMonogram(input({ layout: 'couple', letters: 'AE' }), deps);
    const ls = letters(m.objects);
    expect(ls).toHaveLength(2);
    const heart = m.objects.filter((o) => o.name.startsWith('Heart'));
    expect(heart.length).toBeGreaterThan(0);
    const hb = objectsBox(heart)!;
    const [a, e] = ls.map(inkBox).sort((p, q) => p.minX - q.minX);
    expect(hb.minX).toBeGreaterThan(a.maxX);
    expect(hb.maxX).toBeLessThan(e.minX);
  });

  it('single: one letter; extra letters are ignored', () => {
    const m = buildMonogram(input({ layout: 'single', letters: 'DXY' }), deps);
    expect(letters(m.objects).map((o) => spec(o).text)).toEqual(['D']);
  });

  it("ornaments: 'around' surrounds the letters, 'below' sits under them, 'sides' on both sides", () => {
    const around = buildMonogram(input({ layout: 'single', letters: 'D', ornament: 'kasnak.laurel-wreath' }), deps);
    const d = inkBox(letters(around.objects)[0]);
    const wreath = objectsBox(around.objects.filter((o) => o.shape.type !== 'text'))!;
    expect(wreath.minX).toBeLessThan(d.minX - 3);
    expect(wreath.maxX).toBeGreaterThan(d.maxX + 3);
    expect(wreath.minY).toBeLessThan(d.minY);
    expect(wreath.maxY).toBeGreaterThan(d.maxY);

    const below = buildMonogram(input({ ornament: 'kasnak.flourish' }), deps);
    const fl = objectsBox(below.objects.filter((o) => o.shape.type !== 'text'))!;
    const lettersBottom = Math.max(...letters(below.objects).map((o) => inkBox(o).maxY));
    expect(fl.minY).toBeGreaterThan(lettersBottom);

    const sides = buildMonogram(input({ ornament: 'kasnak.laurel-branch' }), deps);
    const branches = sides.objects.filter((o) => o.shape.type !== 'text');
    const ink = letters(sides.objects).map(inkBox);
    const left = Math.min(...ink.map((b) => b.minX));
    const right = Math.max(...ink.map((b) => b.maxX));
    const half = branches.length / 2;
    expect(objectsBox(branches.slice(0, half))!.maxX).toBeLessThan(left);
    expect(objectsBox(branches.slice(half))!.minX).toBeGreaterThan(right);
  });

  it('frame: fitted around letters and ornaments, in its own colour; same colours sew together', () => {
    const m = buildMonogram(input({ ornament: 'kasnak.flourish', frame: 'rounded-badge', colours: { ...colours, ornament: colours.frame } }), deps);
    const frame = m.objects.filter((o) => o.name.startsWith('Frame'));
    expect(frame.length).toBe(2);
    const fb = objectsBox(frame)!;
    const content = objectsBox(m.objects.filter((o) => !o.name.startsWith('Frame') && o.shape.type !== 'text'))!;
    expect(fb.minY).toBeLessThan(content.minY);
    expect(fb.maxY).toBeGreaterThan(content.maxY);
    expect(m.threads[frame[0].thread]).toEqual(colours.frame);
    // gold (ornament + frame), navy, wine: three blocks, each thread used in one run
    const runs = m.objects.map((o) => o.thread).filter((t, i, a) => i === 0 || a[i - 1] !== t);
    expect(runs).toHaveLength(m.threads.length);
    expect(m.threads).toHaveLength(3);
  });

  it('centre option moves everything; no letters gives nothing; unknown boxes use estimates', () => {
    const a = buildMonogram(input({ frame: 'circle' }), deps);
    const b = buildMonogram(input({ frame: 'circle', centre: { x: 40, y: -20 } }), deps);
    expect(b.bounds.min.x - a.bounds.min.x).toBeCloseTo(40, 3);
    expect(b.bounds.min.y - a.bounds.min.y).toBeCloseTo(-20, 3);
    expect(buildMonogram(input({ letters: '  ' }), deps).objects).toHaveLength(0);
    const est = buildMonogram(input({}), { box: () => null, element: getElement });
    expect(letters(est.objects)).toHaveLength(3);
    expect(estimateBox(serif, 'I').max.x).toBeLessThan(estimateBox(serif, 'M').max.x);
  });

  it('bezierThrough interpolates the four values', () => {
    const [y0, c1, c2, y3] = bezierThrough(1, 3, 2, 5);
    const at = (t: number) => (1 - t) ** 3 * y0 + 3 * (1 - t) ** 2 * t * c1 + 3 * (1 - t) * t * t * c2 + t ** 3 * y3;
    expect(at(0)).toBeCloseTo(1);
    expect(at(1 / 3)).toBeCloseTo(3);
    expect(at(2 / 3)).toBeCloseTo(2);
    expect(at(1)).toBeCloseTo(5);
  });
});
