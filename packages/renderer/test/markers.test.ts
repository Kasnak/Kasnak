// Display filters (CV-10) and the flat thread look (CV-09): pure layer building, option merging,
// frame style, and the WebGL2 / Canvas2D draw structure with mock contexts.

import { describe, expect, it } from 'vitest';
import { buildFunctionMarkers, buildNeedlePoints, createStitchRenderer, decodeStitchBuffer, markerCountAtProgress, packOutlines } from '../src/index';
import { CMD_COLOR_CHANGE, CMD_STOP, CMD_TRIM } from '../src/buffer';
import { computeFrameStyle, createFrameStyle, DEFAULT_OPTIONS, mergeOptions } from '../src/style';
import type { ExtendedRenderOptions } from '../src/types';
import { C, E, J, P, S, T, enc } from './helpers';

// 0 S, 1 S, 2 S, 3 T, 4 C, 5 J, 6 S, 7 S, 8 P, 9 S, 10 T, 11 E
const STREAM = enc([S(0, 0), S(1, 0), S(2, 0), T(0), C(0), J(10, 10, 1), S(10, 10, 1), S(11, 10, 1), P(1), S(12, 10, 1), T(1), E(1)]);

describe('needle points', () => {
  it('one point per finite stitch command, in command order', () => {
    const p = buildNeedlePoints(decodeStitchBuffer(STREAM));
    expect(p.count).toBe(6);
    expect(Array.from(p.cmd)).toEqual([0, 1, 2, 6, 7, 9]);
    expect(Array.from(p.coords.subarray(6, 8))).toEqual([10, 10]);
    expect(Array.from(p.block)).toEqual([0, 0, 0, 1, 1, 1]);
  });

  it('skips non-finite stitches', () => {
    const p = buildNeedlePoints(decodeStitchBuffer(enc([S(0, 0), S(Number.NaN, 1), S(2, 2)])));
    expect(Array.from(p.cmd)).toEqual([0, 2]);
  });
});

describe('function markers', () => {
  it('trim, colour change and stop at the needle position; colour change shows the next thread', () => {
    const m = buildFunctionMarkers(decodeStitchBuffer(STREAM));
    expect(Array.from(m.kind)).toEqual([CMD_TRIM, CMD_COLOR_CHANGE, CMD_STOP, CMD_TRIM]);
    expect(Array.from(m.cmd)).toEqual([3, 4, 8, 10]);
    // trim + colour change at (2, 0): side by side
    expect(Array.from(m.coords.subarray(0, 4))).toEqual([2, 0, 2, 0]);
    expect(Array.from(m.slot)).toEqual([0, 1, 0, 0]);
    expect(m.block[1]).toBe(1); // next thread after the colour change of block 0
    expect(Array.from(m.coords.subarray(4, 6))).toEqual([11, 10]); // stop at the needle
  });

  it('uses the command coordinates before any needle position, and drops non-finite ones', () => {
    const m = buildFunctionMarkers(decodeStitchBuffer(enc([{ x: 3, y: 4, kind: CMD_TRIM }, { x: Number.NaN, y: 0, kind: CMD_STOP }, S(1, 1)])));
    expect(m.count).toBe(1);
    expect(Array.from(m.coords)).toEqual([3, 4]);
  });

  it('progress shows markers whose command happened', () => {
    const m = buildFunctionMarkers(decodeStitchBuffer(STREAM));
    expect(markerCountAtProgress(m, undefined, 12)).toBe(4);
    expect(markerCountAtProgress(m, 0, 12)).toBe(0);
    expect(markerCountAtProgress(m, 3, 12)).toBe(0);
    expect(markerCountAtProgress(m, 4, 12)).toBe(1);
    expect(markerCountAtProgress(m, 4.5, 12)).toBe(1);
    expect(markerCountAtProgress(m, 9, 12)).toBe(3);
    expect(markerCountAtProgress(m, 99, 12)).toBe(4);
  });
});

describe('options and frame style', () => {
  it('merges the display options and clamps flat shading', () => {
    const o: ExtendedRenderOptions = { ...DEFAULT_OPTIONS };
    expect(o.showStitches).toBe(true);
    mergeOptions(o, { showStitches: false, needlePoints: true, functionMarkers: true, flatShading: 3 });
    expect(o).toMatchObject({ showStitches: false, needlePoints: true, functionMarkers: true, flatShading: 1 });
    mergeOptions(o, { flatShading: undefined });
    expect(o.flatShading).toBe(0);
    mergeOptions(o, { mode: 'realistic' }); // untouched keys stay
    expect(o.needlePoints).toBe(true);
  });

  it('flat shading only applies once a thread is a few pixels wide', () => {
    const f = createFrameStyle();
    const opts = { ...DEFAULT_OPTIONS, flatShading: 0.6 };
    expect(computeFrameStyle(f, 2, 1, opts).flatShade).toBe(0); // 0.8 px thread
    expect(computeFrameStyle(f, 30, 1, opts).flatShade).toBeCloseTo(0.6); // 12 px thread
    expect(computeFrameStyle(f, 30, 1, { ...opts, flatShading: 0 }).flatShade).toBe(0);
    // the thread keeps its real width in flat mode: 0.4 mm × 30 px/mm
    expect(f.threadHalfWidthPx).toBeCloseTo(6);
  });

  it('needle points fade in with zoom', () => {
    const f = createFrameStyle();
    expect(computeFrameStyle(f, 1, 1, DEFAULT_OPTIONS).pointAlpha).toBe(0);
    expect(computeFrameStyle(f, 10, 1, DEFAULT_OPTIONS).pointAlpha).toBe(1);
  });
});

// --- back ends -------------------------------------------------------------------------------

type Call = { name: string; args: unknown[] };

function mockGl(): { gl: WebGL2RenderingContext; calls: Call[] } {
  const calls: Call[] = [];
  const constants = new Map<string, number>();
  const special: Record<string, (...args: unknown[]) => unknown> = {
    isContextLost: () => false,
    getShaderParameter: () => true,
    getProgramParameter: () => true,
    getParameter: () => new Int32Array([8192, 8192]),
    getUniformLocation: (_p, name) => ({ name }),
    getShaderInfoLog: () => '',
    getProgramInfoLog: () => '',
  };
  const gl = new Proxy(
    {},
    {
      get(_t, prop: string | symbol) {
        if (typeof prop !== 'string') return undefined;
        if (/^[A-Z0-9_]+$/.test(prop)) {
          if (!constants.has(prop)) constants.set(prop, 0x1000 + constants.size);
          return constants.get(prop);
        }
        return (...args: unknown[]) => {
          calls.push({ name: prop, args });
          if (prop in special) return special[prop](...args);
          if (prop.startsWith('create')) return { kind: prop };
          return undefined;
        };
      },
    },
  ) as WebGL2RenderingContext;
  return { gl, calls };
}

function canvasWith(contexts: Record<string, unknown>): HTMLCanvasElement {
  return {
    width: 300,
    height: 150,
    getContext: (type: string) => contexts[type] ?? null,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  } as unknown as HTMLCanvasElement;
}

describe('WebGL2 display filters', () => {
  it('draws points and markers as extra layers, hides stitches, and uploads only when switched on', () => {
    const { gl, calls } = mockGl();
    const r = createStitchRenderer(canvasWith({ webgl2: gl }));
    r.resize(200, 100, 1);
    r.setPattern(STREAM, ['#ff0000', '#0000ff']);
    r.setView({ centerX: 5, centerY: 5, zoom: 10 });
    calls.length = 0;
    r.setOptions({ needlePoints: true, functionMarkers: true });
    expect(calls.filter((c) => c.name === 'bufferData')).toHaveLength(2); // built + uploaded once
    calls.length = 0;
    r.render();
    expect(calls.some((c) => c.name === 'bufferData')).toBe(false);
    // stitches, point halo, point ink
    expect(calls.filter((c) => c.name === 'drawElementsInstanced').map((c) => c.args[4])).toEqual([4, 6, 6]);
    const markerDraw = calls.find((c) => c.name === 'drawArraysInstanced');
    expect(markerDraw?.args[3]).toBe(4);

    r.setOptions({ showStitches: false, progress: 7 });
    calls.length = 0;
    r.render();
    // stitches hidden; points up to command 6 (4), markers up to command 6 (2)
    expect(calls.filter((c) => c.name === 'drawElementsInstanced').map((c) => c.args[4])).toEqual([4, 4]);
    expect(calls.find((c) => c.name === 'drawArraysInstanced')?.args[3]).toBe(2);

    r.setOptions({ needlePoints: false, functionMarkers: false, showStitches: true, progress: undefined, flatShading: 1 });
    r.setView({ centerX: 5, centerY: 5, zoom: 40 });
    calls.length = 0;
    r.render();
    expect(calls.filter((c) => c.name === 'drawElementsInstanced')).toHaveLength(1);
    expect(calls.some((c) => c.name === 'drawArraysInstanced')).toBe(false);
    const shade = calls.find((c) => c.name === 'uniform1f' && (c.args[0] as { name: string }).name === 'u_shade');
    expect(shade?.args[1]).toBeCloseTo(1); // 16 px thread: full flat shading
    r.dispose();
  });
});

describe('Canvas2D display filters', () => {
  it('draws markers and points without throwing and skips stitches when hidden', () => {
    const log: string[] = [];
    const ctx = new Proxy(
      {},
      {
        get(_t, prop: string | symbol) {
          if (typeof prop !== 'string') return undefined;
          return (...args: unknown[]) => {
            log.push(prop);
            void args;
          };
        },
        set() {
          return true;
        },
      },
    ) as unknown as CanvasRenderingContext2D;
    const r = createStitchRenderer(canvasWith({ '2d': ctx }), { preferBackend: 'canvas2d' });
    expect(r.backend).toBe('canvas2d');
    r.resize(200, 100, 1);
    r.setPattern(STREAM, ['#ff0000', '#0000ff']);
    r.setView({ centerX: 5, centerY: 5, zoom: 10 });
    r.setOptions({ showStitches: false, needlePoints: true, functionMarkers: true });
    log.length = 0;
    r.render();
    expect(log.filter((n) => n === 'arc').length).toBe(6 * 2 + 4 * 3); // points (halo + ink) + markers (3 discs each)
    expect(log.includes('lineTo')).toBe(true); // marker glyphs
  });
});


describe('outlines (setOutlines)', () => {
  it('packs open and closed polylines into line + halo segments; halo contrasts with the line', () => {
    const p = packOutlines([
      { points: [0, 0, 10, 0, 10, 10], closed: true, color: '#ffffff' },
      { points: [0, 0, 5, 5], color: '#000000' },
      { points: [1, 1], color: '#ff0000' },
    ]);
    expect(p.count).toBe(4); // triangle (3) + one segment; a single point is dropped
    const halo = new Uint8Array(p.halos);
    expect(Array.from(halo.subarray(16, 19))).toEqual([20, 22, 26]); // dark halo under white
    expect(Array.from(halo.subarray(3 * 24 + 16, 3 * 24 + 19))).toEqual([255, 255, 255]); // light under black
    const f = new Float32Array(p.lines);
    expect(Array.from(f.subarray(2 * 6, 2 * 6 + 4))).toEqual([10, 10, 0, 0]); // closing segment
  });

  it('WebGL2: two instanced draws (halo, line), uploaded once, none when cleared', () => {
    const { gl, calls } = mockGl();
    const r = createStitchRenderer(canvasWith({ webgl2: gl }));
    r.resize(100, 100, 1);
    r.setPattern(enc([]), []);
    calls.length = 0;
    r.setOutlines([{ points: [0, 0, 10, 0, 10, 10, 0, 10], closed: true, color: '#336699' }]);
    expect(calls.filter((c) => c.name === 'bufferData')).toHaveLength(2);
    calls.length = 0;
    r.render();
    expect(calls.filter((c) => c.name === 'drawElementsInstanced').map((c) => c.args[4])).toEqual([4, 4]);
    expect(calls.some((c) => c.name === 'bufferData')).toBe(false);
    r.setOutlines(null);
    calls.length = 0;
    r.render();
    expect(calls.filter((c) => c.name === 'drawElementsInstanced')).toHaveLength(0);
    r.dispose();
  });
});
