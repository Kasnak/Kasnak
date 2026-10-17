import { describe, expect, it } from 'vitest';
import { buildPalette, FALLBACK_COLORS, MAX_PALETTE_SIZE, paletteToCss, parseHexColor } from '../src/color';
import {
  computeFrameStyle,
  createFrameStyle,
  DEFAULT_OPTIONS,
  DIMMED_ALPHA,
  jumpTintFor,
  maxBlockOf,
  mergeOptions,
  smoothstep,
  threadWidthOf,
} from '../src/style';
import type { ExtendedRenderOptions } from '../src/types';
import { fitView, isValidView, panBy, screenToWorld, worldToScreen, zoomAt } from '../src/view';
import { decodeStitchBuffer } from '../src/buffer';
import { S, enc } from './helpers';

describe('parseHexColor', () => {
  it('parses the supported forms', () => {
    expect(parseHexColor('#ff8000')).toEqual([255, 128, 0, 255]);
    expect(parseHexColor('FF8000')).toEqual([255, 128, 0, 255]);
    expect(parseHexColor('#f80')).toEqual([255, 136, 0, 255]);
    expect(parseHexColor('#f808')).toEqual([255, 136, 0, 136]);
    expect(parseHexColor('#11223344')).toEqual([17, 34, 51, 68]);
    expect(parseHexColor(' #abcdef ')).toEqual([171, 205, 239, 255]);
  });

  it('rejects junk', () => {
    for (const bad of ['', '#', '#12', '#12345', 'red', '#gg0000', 'rgb(1,2,3)']) expect(parseHexColor(bad)).toBeNull();
    expect(parseHexColor(undefined)).toBeNull();
    expect(parseHexColor(null)).toBeNull();
  });
});

describe('buildPalette', () => {
  it('uses thread colours per block and fallbacks for missing/invalid ones', () => {
    const p = buildPalette(['#102030', 'nope'], 3);
    expect(p.length).toBe(12);
    expect(Array.from(p.subarray(0, 4))).toEqual([16, 32, 48, 255]);
    const f1 = parseHexColor(FALLBACK_COLORS[1]);
    const f2 = parseHexColor(FALLBACK_COLORS[2]);
    expect(Array.from(p.subarray(4, 8))).toEqual(f1);
    expect(Array.from(p.subarray(8, 12))).toEqual(f2);
    expect(paletteToCss(p)[0]).toBe('rgb(16 32 48)');
  });

  it('always returns at least one entry, forces opaque, and caps hostile sizes', () => {
    expect(buildPalette([], 0).length).toBe(4);
    expect(buildPalette(['#10203080'], 1)[3]).toBe(255);
    expect(buildPalette([], 1 << 24).length).toBe(MAX_PALETTE_SIZE * 4);
  });
});

describe('view math', () => {
  const view = { centerX: 10, centerY: -5, zoom: 4 };

  it('matches the contract mapping and round-trips', () => {
    expect(worldToScreen(view, 800, 600, 10, -5)).toEqual({ x: 400, y: 300 });
    expect(worldToScreen(view, 800, 600, 12, -4)).toEqual({ x: 408, y: 304 });
    const w = screenToWorld(view, 800, 600, 123, 456);
    const s = worldToScreen(view, 800, 600, w.x, w.y);
    expect(s.x).toBeCloseTo(123, 9);
    expect(s.y).toBeCloseTo(456, 9);
  });

  it('zoomAt keeps the anchor point fixed', () => {
    const before = screenToWorld(view, 800, 600, 100, 50);
    const z = zoomAt(view, 800, 600, 100, 50, 2.5);
    expect(z.zoom).toBe(10);
    const after = screenToWorld(z, 800, 600, 100, 50);
    expect(after.x).toBeCloseTo(before.x, 9);
    expect(after.y).toBeCloseTo(before.y, 9);
  });

  it('panBy moves content with the pointer', () => {
    const p = panBy(view, 40, -20);
    expect(worldToScreen(p, 800, 600, 10, -5)).toEqual({ x: 440, y: 280 });
  });

  it('fitView fits the bounds inside the padded canvas', () => {
    const v = fitView({ minX: -50, minY: -20, maxX: 50, maxY: 20 }, 1000, 500, 50);
    expect(v.centerX).toBe(0);
    expect(v.centerY).toBe(0);
    expect(v.zoom).toBe(9); // min(900 / 100, 400 / 40)
    expect(fitView(null, 1000, 1000, 0).zoom).toBe(10);
    expect(fitView({ minX: 1, minY: 1, maxX: 1, maxY: 1 }, 100, 100, 0, 50).zoom).toBe(50);
  });

  it('isValidView', () => {
    expect(isValidView(view)).toBe(true);
    expect(isValidView({ centerX: 0, centerY: 0, zoom: 0 })).toBe(false);
    expect(isValidView({ centerX: NaN, centerY: 0, zoom: 1 })).toBe(false);
    expect(isValidView(null)).toBe(false);
  });
});

describe('frame style', () => {
  const opts = (o: Partial<ExtendedRenderOptions> = {}): ExtendedRenderOptions => ({ ...DEFAULT_OPTIONS, ...o });

  it('thread width is 0.4 mm in world units, never below 1 device px', () => {
    const f = createFrameStyle();
    computeFrameStyle(f, 10, 2, opts()); // 20 device px per mm
    expect(f.pxPerMm).toBe(20);
    expect(f.threadHalfWidthPx).toBeCloseTo(4, 9);
    computeFrameStyle(f, 0.5, 1, opts()); // 0.2 px thread -> clamped
    expect(f.threadHalfWidthPx).toBe(0.5);
    computeFrameStyle(f, 10, 1, opts({ threadWidthMm: 1 }));
    expect(f.threadHalfWidthPx).toBe(5);
  });

  it('fades detail when zoomed out and dims the pattern', () => {
    const f = createFrameStyle();
    computeFrameStyle(f, 1, 1, opts());
    expect(f.detail).toBe(0);
    expect(f.textureDetail).toBe(0);
    expect(f.shadowAlpha).toBe(0);
    computeFrameStyle(f, 60, 1, opts({ dimmed: true }));
    expect(f.detail).toBe(1);
    expect(f.textureDetail).toBe(1);
    expect(f.patternAlpha).toBe(DIMMED_ALPHA);
  });

  it('smoothstep and threadWidthOf', () => {
    expect(smoothstep(0, 1, -1)).toBe(0);
    expect(smoothstep(0, 1, 0.5)).toBe(0.5);
    expect(smoothstep(0, 1, 2)).toBe(1);
    expect(threadWidthOf(opts())).toBe(0.4);
    expect(threadWidthOf(opts({ threadWidthMm: 100 }))).toBe(3);
  });
});

describe('mergeOptions', () => {
  it('merges partial options; explicit undefined resets optional fields', () => {
    const o: ExtendedRenderOptions = { ...DEFAULT_OPTIONS };
    mergeOptions(o, { mode: 'realistic', progress: 10, background: '#ffffff', dimmed: true });
    expect(o).toMatchObject({ mode: 'realistic', progress: 10, background: '#ffffff', dimmed: true, showJumps: false });
    mergeOptions(o, { showJumps: true });
    expect(o.progress).toBe(10);
    mergeOptions(o, { progress: undefined, background: undefined });
    expect(o.progress).toBeUndefined();
    expect(o.background).toBeUndefined();
    mergeOptions(o, { mode: 'bogus' as never, progress: NaN });
    expect(o.mode).toBe('realistic');
    expect(o.progress).toBeUndefined();
  });

  it('maxBlockOf', () => {
    expect(maxBlockOf(decodeStitchBuffer(enc([S(0, 0, 3), S(0, 0, 1)])))).toBe(3);
    expect(maxBlockOf(decodeStitchBuffer(new ArrayBuffer(0)))).toBe(-1);
  });
});

describe('jumpTintFor', () => {
  it('picks a grey that contrasts with the background', () => {
    expect(jumpTintFor(undefined)).toBeLessThan(0.5);
    expect(jumpTintFor('#ffffff')).toBeLessThan(0.5);
    expect(jumpTintFor('#efe9dc')).toBeLessThan(0.5);
    expect(jumpTintFor('#1d2b45')).toBeGreaterThan(0.5);
    expect(jumpTintFor('#000000')).toBeGreaterThan(0.5);
    expect(jumpTintFor('#00000000')).toBeLessThan(0.5); // transparent: unknown backdrop
    expect(jumpTintFor('garbage')).toBeLessThan(0.5);
  });
});
