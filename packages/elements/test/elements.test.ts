// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import type { KObject, Point } from '@kasnak/engine-api';
import {
  CATEGORIES,
  CATEGORY_NAMES,
  ELEMENTS,
  FRAMES,
  LICENSE,
  MONOGRAM_LAYOUTS,
  ORNAMENTS,
  UUID_RE,
  elementDesign,
  fold,
  getElement,
  objectsBox,
  previewSvg,
  searchElements,
  stableUuid,
} from '../src/index';
import { flattenPath } from '../src/kit/path';

const parse = (svg: string): Document => new DOMParser().parseFromString(svg, 'image/svg+xml');

function finitePoints(o: KObject): Point[] {
  const sh = o.shape;
  if (sh.type === 'path') return flattenPath(sh.path).flatMap((l) => l.points);
  if (sh.type === 'column') return [...flattenPath(sh.rail_a), ...flattenPath(sh.rail_b)].flatMap((l) => l.points);
  return [];
}

describe('catalogue', () => {
  it('has the required ornaments, frames and monogram layouts with unique ids', () => {
    expect(ORNAMENTS.length).toBeGreaterThanOrEqual(12);
    expect(FRAMES.map((f) => f.id)).toEqual(['circle', 'oval', 'double-ring', 'scalloped-circle', 'rounded-badge', 'rectangle-corners', 'diamond', 'shield']);
    expect(MONOGRAM_LAYOUTS.map((l) => l.id)).toEqual(['classic', 'stacked', 'circle', 'single', 'interlocked', 'couple']);
    expect(new Set(ELEMENTS.map((e) => e.id)).size).toBe(ELEMENTS.length);
    for (const id of ['flourish', 'laurel-branch', 'laurel-wreath', 'scroll', 'corner-swirl', 'divider', 'heart-wreath', 'stars', 'leaf-sprig', 'ribbon-banner', 'crown', 'flower', 'heart']) {
      expect(getElement(`kasnak.${id}`), id).toBeTruthy();
    }
    expect(ELEMENTS.filter((e) => e.category === 'frames')).toHaveLength(8);
    expect(ELEMENTS.filter((e) => e.category === 'monograms')).toHaveLength(6);
  });

  it('names in English and Turkish, lower-case tags, known categories, AGPL licence', () => {
    for (const c of CATEGORIES) {
      expect(CATEGORY_NAMES[c].en).toBeTruthy();
      expect(CATEGORY_NAMES[c].tr).toBeTruthy();
    }
    for (const e of ELEMENTS) {
      expect(e.name.en.trim(), e.id).toBeTruthy();
      expect(e.name.tr.trim(), e.id).toBeTruthy();
      expect(CATEGORIES).toContain(e.category);
      expect(e.tags.length, e.id).toBeGreaterThan(2);
      for (const t of e.tags) expect(t, e.id).toBe(t.toLocaleLowerCase('tr'));
      expect(e.license).toBe(LICENSE);
      expect(LICENSE).toBe('AGPL-3.0-or-later');
    }
  });
});

describe('element data (.kas-compatible fragments)', () => {
  const drawn = ELEMENTS.filter((e) => e.objects.length > 0);

  it('every object has a UUID id (unique), a valid thread and finite geometry', () => {
    const ids = new Set<string>();
    for (const e of drawn) {
      for (const o of e.objects) {
        expect(o.id, e.id).toMatch(UUID_RE);
        expect(ids.has(o.id), `${e.id} duplicate id`).toBe(false);
        ids.add(o.id);
        expect(o.thread).toBeGreaterThanOrEqual(0);
        expect(o.thread).toBeLessThan(e.threads.length);
        expect(o.transform).toBeUndefined();
        expect(o.underlay).toEqual({ mode: 'auto' });
        const pts = finitePoints(o);
        expect(pts.length, `${e.id} ${o.name}`).toBeGreaterThan(1);
        for (const p of pts) expect(Number.isFinite(p.x) && Number.isFinite(p.y)).toBe(true);
      }
      for (const t of e.threads) expect(t.color).toMatch(/^#[0-9a-f]{6}$/);
    }
  });

  it('is centred on (0, 0), and its size is its bounds', () => {
    for (const e of drawn) {
      const b = objectsBox(e.objects)!;
      expect(Math.abs((b.minX + b.maxX) / 2), e.id).toBeLessThan(0.01);
      expect(Math.abs((b.minY + b.maxY) / 2), e.id).toBeLessThan(0.01);
      expect(e.size.width).toBeCloseTo(b.maxX - b.minX, 2);
      expect(e.size.height).toBeCloseTo(b.maxY - b.minY, 2);
    }
  });

  it('fits a 100 × 100 mm hoop and uses at most two threads (ornaments) / one (frames)', () => {
    for (const e of drawn) {
      expect(e.size.width, e.id).toBeLessThanOrEqual(100);
      expect(e.size.height, e.id).toBeLessThanOrEqual(100);
      expect(e.threads.length, e.id).toBeLessThanOrEqual(e.category === 'frames' ? 1 : 2);
      expect(e.objects.length, e.id).toBeLessThanOrEqual(24);
    }
  });

  it('sews sensibly: satin columns and lines stay within 7 mm, columns have rungs on their rails, fills are closed', () => {
    for (const e of drawn) {
      for (const o of e.objects) {
        const sh = o.shape;
        if (sh.type === 'column') {
          expect(o.stitch.type).toBe('satin');
          expect(sh.rail_a.subpaths).toHaveLength(1);
          expect(sh.rail_b.subpaths).toHaveLength(1);
          expect(sh.rungs.length, `${e.id} ${o.name}`).toBeGreaterThanOrEqual(2);
          const railA = sh.rail_a.subpaths[0].nodes.map((n) => `${n.p.x},${n.p.y}`);
          const railB = sh.rail_b.subpaths[0].nodes.map((n) => `${n.p.x},${n.p.y}`);
          for (const [p, q] of sh.rungs) {
            expect(Math.hypot(p.x - q.x, p.y - q.y), `${e.id} ${o.name}`).toBeLessThanOrEqual(7);
            expect(railA).toContain(`${p.x},${p.y}`);
            expect(railB).toContain(`${q.x},${q.y}`);
          }
        } else if (sh.type === 'path') {
          if (o.stitch.type === 'satin') expect(o.stitch.width, `${e.id} ${o.name}`).toBeLessThanOrEqual(7);
          if (o.stitch.type === 'fill') expect(sh.path.subpaths.every((s) => s.closed)).toBe(true);
        }
      }
    }
  });

  it('ids are stable (name-derived UUIDs)', () => {
    expect(stableUuid('kasnak-element:flourish#0')).toBe(stableUuid('kasnak-element:flourish#0'));
    expect(stableUuid('a')).not.toBe(stableUuid('b'));
    expect(stableUuid('x')).toMatch(UUID_RE);
    expect(stableUuid('x')[14]).toBe('8');
  });

  it('becomes a whole design (design.json) with its palette, objects and one group', () => {
    const el = getElement('kasnak.laurel-wreath')!;
    const d = elementDesign(el, 'tr');
    expect(d.meta.name).toBe('Defne çelengi');
    expect(d.meta.notes).toContain('AGPL-3.0-or-later');
    expect(d.settings.defaults_version).toBeGreaterThanOrEqual(3);
    expect(d.palette).toEqual(el.threads);
    expect(d.objects).toHaveLength(el.objects.length);
    expect(d.groups).toHaveLength(1);
    expect(d.groups![0].members).toEqual(el.objects.map((o) => o.id));
    expect(d.groups![0].id).toMatch(UUID_RE);
    // plain JSON (serde round trip)
    expect(JSON.parse(JSON.stringify(d))).toEqual(d);
    // the element itself is not shared with the design
    d.objects[0].name = 'changed';
    expect(el.objects[0].name).not.toBe('changed');
  });

  it("'around' ornaments know their free inner area", () => {
    for (const e of ORNAMENTS.filter((x) => x.role === 'around')) {
      expect(e.inner, e.id).toBeTruthy();
      expect(e.inner!.width).toBeLessThan(e.size.width);
      expect(e.inner!.height).toBeLessThan(e.size.height);
    }
  });
});

describe('previews', () => {
  it('every element previews as a valid SVG with one drawing per object', () => {
    for (const e of ELEMENTS.filter((x) => x.objects.length)) {
      const svg = previewSvg(e.objects, e.threads, { title: e.name.en });
      const doc = parse(svg);
      expect(doc.getElementsByTagName('parsererror')).toHaveLength(0);
      const root = doc.documentElement;
      expect(root.getAttribute('viewBox')).toMatch(/^-?[\d.]+ -?[\d.]+ [\d.]+ [\d.]+$/);
      expect(root.querySelectorAll('path').length).toBe(e.objects.length);
      expect(root.querySelector('title')?.textContent).toBe(e.name.en);
    }
  });

  it('draws text objects as text and escapes it', () => {
    const svg = previewSvg(
      [
        {
          id: 'x',
          name: 'T',
          thread: 0,
          shape: { type: 'text', text: 'A<&>', font: { source: 'builtin', name: 'kasnak-script' }, height_mm: 10, letter_spacing: 0, line_spacing: 1.2, baseline: { type: 'straight' }, align: 'center', glyph_stitch: 'auto', weight: 1, angle_deg: null },
          transform: [1, 0, 0, 1, 5, 5],
          stitch: { type: 'satin', spacing: 0.4, pull_comp: 0.2, pull_comp_percent: 0, short_stitches: true, split_width: 7, width: 3, centre_line: false, angle_deg: null },
          underlay: { mode: 'auto' },
          locks: { tie_in: true, tie_off: true, style: 'none', length: 1, count: 2 },
          visible: true,
          locked: false,
        },
      ],
      [{ color: '#112233', name: 'x' }],
      { background: '#ffffff' },
    );
    const doc = parse(svg);
    expect(doc.getElementsByTagName('parsererror')).toHaveLength(0);
    expect(doc.querySelector('text')?.textContent).toBe('A<&>');
    expect(doc.querySelector('text')?.getAttribute('font-family')).toContain('cursive');
    expect(doc.querySelector('rect')?.getAttribute('fill')).toBe('#ffffff');
  });
});

describe('search', () => {
  it('folds accents and the Turkish i, matches every word in names and tags of both languages', () => {
    expect(fold('Çiçek İĞNE ışık')).toBe('cicek igne isik');
    const ids = (q: string) => searchElements(ELEMENTS, q).map((e) => e.id);
    expect(ids('cicek')).toContain('kasnak.flower');
    expect(ids('defne')).toEqual(expect.arrayContaining(['kasnak.laurel-branch', 'kasnak.laurel-wreath']));
    expect(ids('laurel wreath')).toEqual(['kasnak.laurel-wreath']);
    expect(ids('KALP')).toEqual(expect.arrayContaining(['kasnak.heart', 'kasnak.heart-wreath', 'kasnak.monogram.couple']));
    expect(ids('cerceve').every((id) => id.startsWith('kasnak.frame.') || ['kasnak.corner-swirl', 'kasnak.monogram.single'].includes(id))).toBe(true);
    expect(ids('cerceve').filter((id) => id.startsWith('kasnak.frame.'))).toHaveLength(8);
    expect(ids('')).toHaveLength(ELEMENTS.length);
    expect(ids('zzzz')).toHaveLength(0);
  });
});
