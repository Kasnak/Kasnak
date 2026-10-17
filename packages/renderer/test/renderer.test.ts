// Back-end tests with mock contexts (Node has no WebGL/Canvas). They check the thin glue:
// backend selection, draw-call structure, instance counts, and that frames never upload data.

import { describe, expect, it, vi } from 'vitest';
import { createStitchRenderer } from '../src/index';
import { C, J, S, T, enc } from './helpers';

type Call = { name: string; args: unknown[] };

/** A WebGL2 stand-in: every method records its call; constants are distinct numbers. */
function mockGl(): { gl: WebGL2RenderingContext; calls: Call[]; lost: { value: boolean } } {
  const calls: Call[] = [];
  const lost = { value: false };
  const constants = new Map<string, number>();
  const special: Record<string, (...args: unknown[]) => unknown> = {
    isContextLost: () => lost.value,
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
  return { gl, calls, lost };
}

interface FakeCanvas {
  width: number;
  height: number;
  listeners: Map<string, (e: Event) => void>;
  getContext: (type: string) => unknown;
  addEventListener: (type: string, fn: (e: Event) => void) => void;
  removeEventListener: (type: string) => void;
}

function fakeCanvas(contexts: Record<string, unknown>): FakeCanvas {
  const listeners = new Map<string, (e: Event) => void>();
  return {
    width: 300,
    height: 150,
    listeners,
    getContext: (type: string) => contexts[type] ?? null,
    addEventListener: (type, fn) => listeners.set(type, fn),
    removeEventListener: (type) => listeners.delete(type),
  };
}

const asCanvas = (c: FakeCanvas) => c as unknown as HTMLCanvasElement;

// 3 stitch segments in block 0, 1 in block 1; 1 jump segment (the stitch on the jump target is
// a zero-length travel and is dropped).
const PATTERN = enc([S(0, 0), S(1, 0), S(2, 0), S(3, 1), C(0), J(10, 10, 1), S(10, 10, 1), S(11, 10, 1), T(1)]);

describe('createStitchRenderer: WebGL2 path', () => {
  it('draws one instanced call per layer and never uploads during a frame', () => {
    const { gl, calls } = mockGl();
    const canvas = fakeCanvas({ webgl2: gl });
    const r = createStitchRenderer(asCanvas(canvas));
    expect(r.backend).toBe('webgl2');
    r.resize(400, 300, 2);
    expect(canvas.width).toBe(800);
    expect(canvas.height).toBe(600);
    r.setPattern(PATTERN, ['#ff0000', '#00ff00']);
    expect(r.commandCount).toBe(9);
    expect(r.stitchCount).toBe(6);
    r.setView({ centerX: 5, centerY: 5, zoom: 10 });

    calls.length = 0;
    r.render();
    const draws = calls.filter((c) => c.name === 'drawElementsInstanced');
    expect(draws).toHaveLength(1);
    expect(draws[0].args[1]).toBe(6); // flat: thread quad only
    expect(draws[0].args[4]).toBe(4); // stitch instances
    expect(calls.some((c) => c.name === 'bufferData' || c.name === 'bufferSubData')).toBe(false);

    r.setOptions({ mode: 'realistic', showJumps: true });
    r.setOverlay(enc([S(0, 0), S(1, 1)]), '#ffaa00');
    calls.length = 0;
    r.render();
    const counts = calls.filter((c) => c.name === 'drawElementsInstanced').map((c) => [c.args[1], c.args[4]]);
    // realistic stitches (shadow + thread = 12 indices), jumps, overlay glow, overlay core
    expect(counts).toEqual([
      [12, 4],
      [6, 1],
      [6, 1],
      [6, 1],
    ]);
    expect(calls.some((c) => c.name === 'bufferData')).toBe(false);

    // progress = first 3 commands -> 2 stitch segments, no jumps yet
    r.setOptions({ progress: 3 });
    r.setOverlay(null, '#ffaa00');
    calls.length = 0;
    r.render();
    expect(calls.filter((c) => c.name === 'drawElementsInstanced').map((c) => c.args[4])).toEqual([2]);
    r.setOptions({ progress: 0 });
    calls.length = 0;
    r.render();
    expect(calls.filter((c) => c.name === 'drawElementsInstanced')).toHaveLength(0);
    expect(calls.some((c) => c.name === 'clear')).toBe(true);
    r.dispose();
  });

  it('survives context loss and restores resources', () => {
    const { gl, calls, lost } = mockGl();
    const canvas = fakeCanvas({ webgl2: gl });
    const r = createStitchRenderer(asCanvas(canvas));
    r.resize(100, 100, 1);
    r.setPattern(PATTERN, ['#ff0000']);
    const event = { preventDefault: vi.fn() } as unknown as Event;
    lost.value = true;
    canvas.listeners.get('webglcontextlost')?.(event);
    expect(event.preventDefault).toHaveBeenCalled();
    expect(r.contextLost).toBe(true);
    calls.length = 0;
    r.render();
    r.setPattern(PATTERN, ['#00ff00']); // must not touch GL while lost
    expect(calls).toHaveLength(0);
    lost.value = false;
    canvas.listeners.get('webglcontextrestored')?.(event);
    expect(r.contextLost).toBe(false);
    expect(calls.filter((c) => c.name === 'bufferData').length).toBeGreaterThanOrEqual(5);
    expect(calls.some((c) => c.name === 'drawElementsInstanced')).toBe(true);
    r.dispose();
    expect(canvas.listeners.size).toBe(0);
  });

  it('dispose deletes GL objects and makes further calls no-ops', () => {
    const { gl, calls } = mockGl();
    const r = createStitchRenderer(asCanvas(fakeCanvas({ webgl2: gl })));
    r.dispose();
    expect(calls.filter((c) => c.name === 'deleteBuffer').length).toBe(5);
    expect(calls.filter((c) => c.name === 'deleteProgram').length).toBe(2);
    calls.length = 0;
    r.setPattern(PATTERN, []);
    r.resize(10, 10, 1);
    r.render();
    expect(calls).toHaveLength(0);
  });
});

describe('createStitchRenderer: fallbacks', () => {
  function mock2d() {
    const log: string[] = [];
    let strokeStyle = '';
    const ctx = {
      set strokeStyle(v: string) {
        strokeStyle = v;
        log.push(`style ${v}`);
      },
      get strokeStyle() {
        return strokeStyle;
      },
      fillStyle: '',
      lineWidth: 1,
      lineCap: 'butt',
      lineJoin: 'miter',
      globalAlpha: 1,
      setTransform: () => {},
      clearRect: () => log.push('clear'),
      fillRect: () => log.push('fill'),
      beginPath: () => log.push('begin'),
      moveTo: () => log.push('move'),
      lineTo: () => log.push('line'),
      stroke: () => log.push('stroke'),
      setLineDash: (d: number[]) => log.push(`dash ${d.length}`),
    };
    return { ctx, log };
  }

  it('uses Canvas2D when WebGL2 is unavailable (flat only, batched per colour)', () => {
    const { ctx, log } = mock2d();
    const r = createStitchRenderer(asCanvas(fakeCanvas({ '2d': ctx })));
    expect(r.backend).toBe('canvas2d');
    r.resize(200, 100, 1);
    r.setPattern(PATTERN, ['#ff0000', '#00ff00']);
    r.setOptions({ mode: 'realistic', background: '#ffffff' });
    r.render();
    expect(log.filter((l) => l === 'line')).toHaveLength(4);
    expect(log.filter((l) => l === 'stroke')).toHaveLength(2);
    expect(log).toContain('style rgb(255 0 0)');
    expect(log).toContain('style rgb(0 255 0)');
    expect(log).toContain('fill');

    log.length = 0;
    r.setOptions({ showJumps: true, progress: 2 });
    r.render();
    expect(log.filter((l) => l === 'line')).toHaveLength(1);
    expect(log.filter((l) => l.startsWith('dash'))).toHaveLength(0); // no jump before command 2

    log.length = 0;
    r.setOptions({ progress: undefined });
    r.render();
    expect(log).toContain('dash 2');
    expect(log.filter((l) => l === 'line')).toHaveLength(5);
  });

  it('can be forced to Canvas2D', () => {
    const { gl } = mockGl();
    const { ctx } = mock2d();
    const r = createStitchRenderer(asCanvas(fakeCanvas({ webgl2: gl, '2d': ctx })), { preferBackend: 'canvas2d' });
    expect(r.backend).toBe('canvas2d');
  });

  it('returns an inert renderer when no context is available (e.g. jsdom)', () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const throwing = fakeCanvas({});
    throwing.getContext = () => {
      throw new Error('not implemented');
    };
    for (const canvas of [fakeCanvas({}), throwing]) {
      const r = createStitchRenderer(asCanvas(canvas));
      expect(r.backend).toBe('none');
      r.setPattern(PATTERN, []);
      expect(r.commandCount).toBe(9);
      expect(() => {
        r.resize(10, 10, 1);
        r.setView({ centerX: 0, centerY: 0, zoom: 1 });
        r.setOptions({ mode: 'realistic' });
        r.setOverlay(null, '#fff');
        r.render();
        r.dispose();
      }).not.toThrow();
    }
    warn.mockRestore();
  });
});
