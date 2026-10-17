// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { CATEGORY_NAMES, FABRIC_COLORS, GARMENTS, getGarment, isFabricColor, normalizeColor, placementCorners, productViews } from '../src/index';
import { flattenPath, insideOutline } from '../src/kit/path';

const parse = (svg: string): Document => new DOMParser().parseFromString(svg, 'image/svg+xml');
const COLOURS = ['#ffffff', '#000000', '#c8202f', '#2353b8', '#f4c51c', 'rgb(31, 43, 74)', '#abc'];

describe('catalogue', () => {
  it('has at least 14 views with unique ids and the required products', () => {
    expect(GARMENTS.length).toBeGreaterThanOrEqual(14);
    expect(new Set(GARMENTS.map((g) => g.id)).size).toBe(GARMENTS.length);
    for (const id of [
      'tshirt-front',
      'tshirt-back',
      'polo-front',
      'hoodie-front',
      'hoodie-back',
      'sweatshirt-front',
      'dress-front',
      'cap-front',
      'beanie-front',
      'tote-front',
      'apron-front',
      'towel-corner',
      'bodysuit-front',
      'jacket-back',
      'cushion-front',
      'napkin-front',
    ])
      expect(getGarment(id), id).toBeDefined();
    expect(getGarment('nope')).toBeUndefined();
    expect(productViews('tshirt').map((g) => g.view)).toEqual(['front', 'back']);
  });

  it('has names in English and Turkish, a known category and default colours', () => {
    for (const g of GARMENTS) {
      expect(g.name.en.length, g.id).toBeGreaterThan(0);
      expect(g.name.tr.length, g.id).toBeGreaterThan(0);
      expect(CATEGORY_NAMES[g.category], g.id).toBeDefined();
      expect(g.defaultColors.length, g.id).toBeGreaterThan(0);
      for (const c of g.defaultColors) expect(c).toMatch(/^#[0-9a-f]{6}$/);
      for (const p of g.placements) {
        expect(p.name.en.length).toBeGreaterThan(0);
        expect(p.name.tr.length).toBeGreaterThan(0);
      }
    }
    for (const c of FABRIC_COLORS) expect(isFabricColor(c.hex)).toBe(true);
  });

  it('has realistic real-world sizes (mm)', () => {
    const size = (id: string): { w: number; h: number } => {
      const b = getGarment(id)!.itemBoundsMm;
      return { w: b.maxX - b.minX, h: b.maxY - b.minY };
    };
    // adult M T-shirt: ~730 mm long, 520 mm chest, laid flat with sleeves ~800-850 mm wide
    expect(size('tshirt-front').h).toBeGreaterThan(700);
    expect(size('tshirt-front').h).toBeLessThan(780);
    expect(size('tshirt-front').w).toBeGreaterThan(780);
    expect(size('cap-front').w).toBeGreaterThan(190);
    expect(size('cap-front').w).toBeLessThan(250);
    expect(size('cushion-front').w).toBeCloseTo(454, -1);
    expect(size('napkin-front').w).toBeCloseTo(300, -1);
    expect(size('bodysuit-front').h).toBeLessThan(450);
  });
});

describe('svg', () => {
  it('every SVG is well-formed XML with a millimetre viewBox matching sizeMm', () => {
    for (const g of GARMENTS) {
      for (const c of COLOURS) {
        const doc = parse(g.svg(c));
        expect(doc.getElementsByTagName('parsererror').length, `${g.id} ${c}`).toBe(0);
        const root = doc.documentElement;
        expect(root.tagName).toBe('svg');
        expect(root.getAttribute('viewBox')).toBe(`0 0 ${g.sizeMm.width} ${g.sizeMm.height}`);
        expect(root.getAttribute('width')).toBe(`${g.sizeMm.width}mm`);
        expect(root.getAttribute('height')).toBe(`${g.sizeMm.height}mm`);
      }
    }
  });

  it('the shading mask is well-formed too and has no fabric fill', () => {
    for (const g of GARMENTS) {
      const svg = g.shadingMask!('#c8202f');
      expect(parse(svg).getElementsByTagName('parsererror').length, g.id).toBe(0);
      expect(svg).not.toContain('fill="#c8202f"');
    }
  });

  it('has a transparent background (no full-artboard opaque rectangle) and a soft shadow', () => {
    for (const g of GARMENTS) {
      const svg = g.svg('#ffffff');
      expect(svg).not.toMatch(/<rect[^>]*width="100%"/);
      expect(svg).toContain('feGaussianBlur');
      expect(g.svg('#ffffff', { shadow: false }).length).toBeLessThan(svg.length);
    }
  });

  it('applies the fabric colour and adapts the shading tones', () => {
    for (const g of GARMENTS) {
      const red = g.svg('#C8202F');
      expect(red, g.id).toContain('fill="#c8202f"');
      expect(g.svg('rgb(35, 83, 184)')).toContain('fill="#2353b8"');
      expect(g.svg('#123')).toContain('fill="#112233"');
      expect(red).not.toBe(g.svg('#2353b8', { idPrefix: 'x' }));
    }
    // stitching is darker than white fabric and lighter than black fabric
    const tee = getGarment('tshirt-front')!;
    const stitchOf = (svg: string): string => /stroke="(#[0-9a-f]{6})"[^>]*stroke-dasharray/.exec(svg)![1];
    const lum = (hex: string): number => parseInt(hex.slice(1, 3), 16) + parseInt(hex.slice(3, 5), 16) + parseInt(hex.slice(5, 7), 16);
    expect(lum(stitchOf(tee.svg('#ffffff')))).toBeLessThan(lum('#ffffff'));
    expect(lum(stitchOf(tee.svg('#000000')))).toBeGreaterThan(lum('#000000'));
  });

  it('rejects unsupported colours', () => {
    expect(() => GARMENTS[0].svg('not-a-colour')).toThrow(TypeError);
    expect(isFabricColor('#12345')).toBe(false);
    expect(normalizeColor(' #ABCDEF ')).toBe('#abcdef');
    expect(normalizeColor('rgba(1, 2, 3, 0.5)')).toBe('#010203');
    expect(normalizeColor('rgb(300, 0, 0)')).toBeNull();
  });

  it('ids are unique per call (several SVGs can be inlined in one page) and deterministic with a prefix', () => {
    const g = GARMENTS[0];
    const ids = (svg: string): string[] => [...svg.matchAll(/id="([^"]+)"/g)].map((m) => m[1]);
    const a = ids(g.svg('#fff'));
    const b = ids(g.svg('#fff'));
    expect(a.length).toBeGreaterThan(0);
    expect(new Set(a).size).toBe(a.length);
    expect(a.filter((id) => b.includes(id))).toEqual([]);
    expect(g.svg('#fff', { idPrefix: 'p-' })).toBe(g.svg('#fff', { idPrefix: 'p-' }));
    // every url(#id) reference resolves inside the same document
    for (const item of GARMENTS) {
      const svg = item.svg('#777', { idPrefix: 'q-' });
      const defined = new Set(ids(svg));
      for (const m of svg.matchAll(/url\(#([^)]+)\)/g)) expect(defined.has(m[1]), `${item.id} ${m[1]}`).toBe(true);
    }
  });
});

describe('outline and placements', () => {
  it('itemBounds lie inside the artboard with room for the shadow', () => {
    for (const g of GARMENTS) {
      const b = g.itemBoundsMm;
      if (g.view === 'corner') continue; // cropped view: the item continues beyond the artboard
      expect(b.minX, g.id).toBeGreaterThan(2);
      expect(b.minY, g.id).toBeGreaterThan(2);
      expect(b.maxX, g.id).toBeLessThan(g.sizeMm.width - 2);
      expect(b.maxY, g.id).toBeLessThan(g.sizeMm.height - 2);
    }
  });

  it('every placement area lies inside the item outline', () => {
    for (const g of GARMENTS) {
      const polys = flattenPath(g.outline);
      expect(g.placements.length, g.id).toBeGreaterThan(0);
      expect(new Set(g.placements.map((p) => p.id)).size).toBe(g.placements.length);
      for (const p of g.placements) {
        const c = placementCorners(p);
        // sample the rectangle's edges every 2 mm plus its centre
        const pts: [number, number][] = [[p.center.x, p.center.y]];
        for (let i = 0; i < 4; i++) {
          const a = c[i];
          const b = c[(i + 1) % 4];
          const n = Math.ceil(Math.hypot(b.x - a.x, b.y - a.y) / 2);
          for (let k = 0; k < n; k++) pts.push([a.x + ((b.x - a.x) * k) / n, a.y + ((b.y - a.y) * k) / n]);
        }
        for (const pt of pts) expect(insideOutline(pt, polys), `${g.id}/${p.id} at ${pt.map((v) => v.toFixed(1)).join(',')}`).toBe(true);
        expect(p.maxSize.width).toBeGreaterThan(0);
        expect(p.maxSize.height).toBeGreaterThan(0);
      }
    }
  });

  it('left chest on the T-shirt follows the industry convention', () => {
    const tee = getGarment('tshirt-front')!;
    const lc = tee.placements.find((p) => p.id === 'left-chest')!;
    const centreX = tee.sizeMm.width / 2;
    const hps = tee.itemBoundsMm.minY;
    // wearer's left = viewer's right; ~90-100 mm from the centre line, ~180-200 mm below the HPS
    expect(lc.center.x - centreX).toBeGreaterThanOrEqual(85);
    expect(lc.center.x - centreX).toBeLessThanOrEqual(105);
    expect(lc.center.y - hps).toBeGreaterThanOrEqual(175);
    expect(lc.center.y - hps).toBeLessThanOrEqual(205);
    expect(lc.maxSize.width).toBeLessThanOrEqual(110);
  });

  it('sleeve placements are rotated along the sleeve', () => {
    const tee = getGarment('tshirt-front')!;
    const s = tee.placements.find((p) => p.id === 'left-sleeve')!;
    expect(s.center.x).toBeGreaterThan(tee.sizeMm.width / 2 + 250);
    expect(s.rotationDeg).toBeLessThan(-30);
  });
});
