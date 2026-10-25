// Appliqué fabric layer (AP-07): planning, drawing calls and both back-ends with mock contexts.

import { afterEach, describe, expect, it } from 'vitest';
import { createStitchRenderer } from '../src/index';
import { drawFabricPiecesWith, planFabricRaster, visibleFabrics, type FabricPiece } from '../src/fabric';
import { S, enc } from './helpers';

const square = (x: number, y: number, s: number): number[] => [x, y, x + s, y, x + s, y + s, x, y + s];

const felt: FabricPiece = { rings: [square(0, 0, 20), square(5, 5, 4)], color: '#c82030' };
const later: FabricPiece = { rings: [square(30, 0, 10)], color: '#3060c0', fromCommand: 5 };

/** A 2D context stand-in recording what is drawn. */
function recorder() {
  const log: string[] = [];
  const state: Record<string, unknown> = {};
  const ctx = new Proxy(state, {
    get(t, prop: string) {
      if (prop in t) return t[prop];
      return (...args: unknown[]) => {
        log.push(`${prop}(${args.map((a) => (typeof a === 'number' ? +a.toFixed(3) : String(a))).join(',')})`);
        if (prop === 'createPattern' || prop === 'createImageData') return null;
        return undefined;
      };
    },
    set(t, prop: string, value) {
      t[prop] = value;
      log.push(`${prop}=${typeof value === 'number' ? +value.toFixed(3) : String(value)}`);
      return true;
    },
  }) as unknown as CanvasRenderingContext2D;
  return { ctx, log };
}

afterEach(() => {
  delete (globalThis as { OffscreenCanvas?: unknown }).OffscreenCanvas;
});

describe('fabric pieces', () => {
  it('appear from their placement stop in the simulation', () => {
    expect(visibleFabrics([felt, later], undefined)).toEqual([felt, later]);
    expect(visibleFabrics([felt, later], 3)).toEqual([felt]);
    expect(visibleFabrics([felt, later], 5)).toEqual([felt, later]);
  });

  it('draw even-odd with a shadow, a rim and the plain colour without canvases', () => {
    const { ctx, log } = recorder();
    drawFabricPiecesWith(ctx, [felt, { rings: [[0, 0, 1, 1]], color: '#000000' }], 4, 10, 20);
    expect(log).toContain('setTransform(4,0,0,4,10,20)');
    expect(log.filter((l) => l === 'fill(evenodd)')).toHaveLength(1); // the 2-point ring is skipped
    expect(log.filter((l) => l.startsWith('moveTo'))).toHaveLength(2); // outer ring + hole
    expect(log).toContain('shadowColor=rgba(0, 0, 0, 0.22)');
    expect(log).toContain('shadowOffsetX=0.48'); // 0.12 mm × 4 px/mm
    expect(log).toContain('fillStyle=#c82030'); // no canvas here: plain colour, no weave pattern
    expect(log).toContain('clip(evenodd)');
    expect(log).toContain('stroke()');
    // Missing colour and image: light linen.
    const r2 = recorder();
    drawFabricPiecesWith(r2.ctx, [{ rings: [square(0, 0, 5)] }], 1, 0, 0);
    expect(r2.log).toContain('fillStyle=#d9c7a7');
    // Hostile input draws nothing.
    const r3 = recorder();
    drawFabricPiecesWith(r3.ctx, [{ rings: [[NaN, 0, 1, 1, 2, 2]], color: '#fff' }], 1, 0, 0);
    drawFabricPiecesWith(r3.ctx, [felt], NaN, 0, 0);
    expect(r3.log.filter((l) => l.startsWith('fill('))).toHaveLength(0);
  });

  it('plan a world-space raster at a power-of-two resolution', () => {
    const plan = planFabricRaster(1, [felt], [felt, later], 10, 4096)!;
    expect(plan.pxPerMm).toBe(8);
    expect([plan.minX, plan.minY, plan.width, plan.height]).toEqual([-1, -1, 22, 22]);
    expect([plan.pxWidth, plan.pxHeight]).toEqual([176, 176]);
    // Panning does not change the key; zoom levels and visibility do.
    expect(planFabricRaster(1, [felt], [felt, later], 11, 4096)!.key).toBe(plan.key);
    expect(planFabricRaster(1, [felt], [felt, later], 20, 4096)!.key).not.toBe(plan.key);
    expect(planFabricRaster(1, [felt, later], [felt, later], 10, 4096)!.key).not.toBe(plan.key);
    // Large zoom is limited to the maximum texture side.
    const big = planFabricRaster(1, [felt], [felt], 1000, 1024)!;
    expect(big.pxWidth).toBeLessThanOrEqual(1024);
    expect(planFabricRaster(1, [{ rings: [] }], [], 10, 4096)).toBeNull();
  });
});

// ----- back-ends -------------------------------------------------------------------------------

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

function fakeCanvas(contexts: Record<string, unknown>) {
  return {
    width: 300,
    height: 150,
    getContext: (type: string) => contexts[type] ?? null,
    addEventListener: () => {},
    removeEventListener: () => {},
  } as unknown as HTMLCanvasElement;
}

/** An OffscreenCanvas stand-in whose 2D context records draws. */
function installOffscreen(): string[] {
  const log: string[] = [];
  (globalThis as { OffscreenCanvas?: unknown }).OffscreenCanvas = class {
    width: number;
    height: number;
    constructor(w: number, h: number) {
      this.width = w;
      this.height = h;
      log.push(`canvas ${w}x${h}`);
    }
    getContext() {
      return recorder().ctx;
    }
  };
  return log;
}

describe('fabric layer in the back-ends', () => {
  it('WebGL2: one texture upload per raster; panning reuses it; nothing without pieces', () => {
    const offscreen = installOffscreen();
    const { gl, calls } = mockGl();
    const r = createStitchRenderer(fakeCanvas({ webgl2: gl }));
    r.resize(400, 300, 1);
    r.setPattern(enc([S(0, 0), S(5, 0), S(5, 5)]), ['#000000']);
    r.setView({ centerX: 10, centerY: 10, zoom: 8 });
    calls.length = 0;
    r.render();
    expect(calls.some((c) => c.name === 'texImage2D')).toBe(false);

    r.setFabrics([felt, later]);
    calls.length = 0;
    r.render();
    expect(calls.filter((c) => c.name === 'texImage2D')).toHaveLength(1);
    expect(calls.filter((c) => c.name === 'drawArrays')).toHaveLength(1);
    // The fabric quad is drawn before the stitches.
    const order = calls.map((c) => c.name);
    expect(order.indexOf('drawArrays')).toBeLessThan(order.indexOf('drawElementsInstanced'));

    r.setView({ centerX: 14, centerY: 2, zoom: 8 });
    calls.length = 0;
    r.render();
    expect(calls.filter((c) => c.name === 'texImage2D')).toHaveLength(0);

    // Simulation before the second piece's stop: a new raster without it.
    r.setOptions({ progress: 2 });
    calls.length = 0;
    r.render();
    expect(calls.filter((c) => c.name === 'texImage2D')).toHaveLength(1);
    // Two rasters (the weave tiles are small canvases of their own, made once per colour).
    expect(offscreen.filter((l) => !l.endsWith('32x32'))).toHaveLength(2);

    r.setFabrics(null);
    calls.length = 0;
    r.render();
    expect(calls.some((c) => c.name === 'texImage2D' || c.name === 'drawArrays')).toBe(false);
    r.dispose();
  });

  it('Canvas2D draws the pieces before the stitches', () => {
    const { ctx, log } = recorder();
    const r = createStitchRenderer(fakeCanvas({ '2d': ctx }));
    r.resize(200, 100, 1);
    r.setPattern(enc([S(0, 0), S(5, 0)]), ['#000000']);
    r.render();
    expect(log.some((l) => l === 'fill(evenodd)')).toBe(false);
    r.setFabrics([felt]);
    log.length = 0;
    r.render();
    const fill = log.indexOf('fill(evenodd)');
    expect(fill).toBeGreaterThanOrEqual(0);
    expect(log.indexOf('stroke()')).toBeGreaterThan(fill);
  });
});
