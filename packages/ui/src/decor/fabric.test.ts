// ui-decor (K5, AP-07): appliqué fabric in the stitch renderer — the pieces builder (engine outline,
// colour, photo, placement stop), the canvas switch between flat and realistic views (also in the
// simulator), and the sew-out video.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { createElement } from 'react';
import { defaultStitch, type Design, type KObject, type Polyline, type StitchKind } from '@kasnak/engine-api';
import type { FabricPiece } from '@kasnak/renderer';
import { createI18n } from '../i18n';
import { createMockEngine } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { CMD_JUMP, CMD_STITCH, CMD_STOP, decodeBuffer, encodeBuffer } from '../lib/stitchBuffer';
import { buildFabricPieces, currentFabricPieces, fabricFromCommand, installRendererFabrics, realisticNow, ringsOf } from './fabric';
import { pickFabricImage, setFabric } from './applique';
import { KasnakApp } from '../KasnakApp';
import { recordSewOut } from '../lib/simVideo';

// Every stitch renderer the app or the video makes records its calls here.
const made = vi.hoisted(() => [] as { calls: [string, unknown[]][] }[]);
vi.mock('../canvas/renderer', async (importOriginal) => {
  const real = await importOriginal<typeof import('../canvas/renderer')>();
  return {
    ...real,
    createRenderer: (canvas: HTMLCanvasElement) => {
      const r = real.createRenderer(canvas);
      const rec = { calls: [] as [string, unknown[]][] };
      made.push(rec);
      const spy = (name: string) => (...args: unknown[]) => {
        rec.calls.push([name, args]);
        return (r as unknown as Record<string, (...a: unknown[]) => unknown>)[name](...args);
      };
      return Object.assign(Object.create(r), {
        setPattern: spy('setPattern'),
        setFabrics: spy('setFabrics'),
        setOptions: spy('setOptions'),
      });
    },
  };
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const applique = (name: string, x: number, fabric: Record<string, unknown> | null, extra: Partial<KObject> = {}): KObject => {
  const o = makePathObject(rectanglePath({ x, y: 0 }, { x: x + 20, y: 20 }), 0, name, defaultStitch('applique'));
  if (fabric && o.stitch.type === 'applique') o.stitch = { ...o.stitch, fabric: { color: null, image: null, name: '', ...fabric } } as StitchKind;
  return { ...o, ...extra };
};

function designWith(objects: KObject[]): Design {
  return { ...createMockEngine().mock.getDesign(), objects };
}

async function setup(objects: KObject[]) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, design: designWith(objects) });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  return { engine, store, c, d: () => engine.mock.getDesign() };
}

const ring = (pts: [number, number][], closed = true): Polyline => ({ points: pts.map(([x, y]) => ({ x, y })), closed });

describe('fabric pieces (AP-07)', () => {
  it('outline from the engine, colour, photo, placement stop', () => {
    const a = applique('A', 0, { color: '#c8102e', name: 'Red felt' });
    const b = applique('B', 30, { image: 'felt.png' });
    const hidden = applique('Hidden', 60, { color: '#000000' }, { visible: false });
    const guide = applique('Guide', 90, { color: '#000000' }, { guide: true });
    const bare = applique('Bare', 120, null);
    const fill = makePathObject(rectanglePath({ x: 0, y: 40 }, { x: 10, y: 50 }), 0, 'Fill', defaultStitch('fill'));
    const outlines = new Map<string, Polyline[]>([
      [a.id, [ring([[0, 0], [20, 0], [20, 20], [0, 20]]), ring([[0, 0], [5, 5]], false)]],
      [b.id, [ring([[30, 0], [50, 0], [50, 20]])]],
      [hidden.id, [ring([[60, 0], [80, 0], [80, 20]])]],
    ]);
    const photo = { width: 4, height: 4 } as unknown as CanvasImageSource;
    // A: placement stitches, stop, tack-down…; B starts at 6 and has no stop
    const decoded = decodeBuffer(
      encodeBuffer([
        { x: 0, y: 0, kind: CMD_JUMP, block: 0 },
        { x: 0, y: 0, kind: CMD_STITCH, block: 0 },
        { x: 20, y: 0, kind: CMD_STITCH, block: 0 },
        { x: 20, y: 0, kind: CMD_STOP, block: 0 },
        { x: 20, y: 20, kind: CMD_STITCH, block: 0 },
        { x: 30, y: 0, kind: CMD_JUMP, block: 0 },
        { x: 30, y: 0, kind: CMD_STITCH, block: 0 },
        { x: 50, y: 0, kind: CMD_STITCH, block: 0 },
      ]),
    );
    const starts = [
      { id: a.id, start: 1 },
      { id: b.id, start: 6 },
    ];
    const pieces = buildFabricPieces({ design: designWith([a, b, hidden, guide, bare, fill]), outlines, images: new Map([['felt.png', photo]]), decoded, starts });
    expect(pieces).toHaveLength(2);
    expect(pieces[0]).toEqual({ rings: [[0, 0, 20, 0, 20, 20, 0, 20]], color: '#c8102e', tileMm: 40, fromCommand: 3 });
    expect(pieces[1]).toMatchObject({ rings: [[30, 0, 50, 0, 50, 20]], color: null, image: photo, tileMm: 40, fromCommand: 6 });
    // without the photo (still loading): the colour only; without ranges: always shown
    const plain = buildFabricPieces({ design: designWith([b]), outlines, images: new Map() });
    expect(plain[0].image).toBeUndefined();
    expect(plain[0].fromCommand).toBeUndefined();
    // no outline yet: left out
    expect(buildFabricPieces({ design: designWith([a]), outlines: new Map(), images: new Map() })).toEqual([]);
    expect(ringsOf([ring([[0, 0], [1, 1]])])).toEqual([]);
    expect(fabricFromCommand(a.id, null, decoded)).toBeUndefined();
    expect(fabricFromCommand('nope', starts, decoded)).toBeUndefined();
    expect(realisticNow({ renderMode: 'flat', simulator: { open: true, realistic: true } as never }, true)).toBe(true);
    expect(realisticNow({ renderMode: 'flat', simulator: { open: true, realistic: true } as never }, false)).toBe(false);
  });
});

describe('fabric in the live view and the simulator', () => {
  it('realistic → the pieces (engine outline, photo once decoded), flat → none; the simulator lays it down at the stop', async () => {
    const bitmap = { decoded: true };
    vi.stubGlobal('createImageBitmap', async () => bitmap);
    const a = applique('Patch', -10, { color: '#1d4e89', name: 'Denim' });
    const { c, engine, store, d } = await setup([a]);
    const calls: (readonly FabricPiece[] | null)[] = [];
    const off = installRendererFabrics(c, { setFabrics: (p) => void calls.push(p), requestRender: () => undefined });
    expect(calls.at(-1)).toBeNull(); // flat view
    store.setState({ renderMode: 'realistic' });
    await waitFor(() => expect(calls.at(-1)?.length).toBe(1));
    const piece = calls.at(-1)![0];
    // the engine's outline of the object (transform applied), the colour, 40 mm tiles
    const outline = (await engine.objectOutlines(a.id)).filter((l) => l.closed)[0];
    expect(Array.from(piece.rings[0])).toEqual(outline.points.flatMap((p) => [p.x, p.y]));
    expect(piece).toMatchObject({ color: '#1d4e89', tileMm: 40 });
    expect(piece.fromCommand).toBeUndefined();
    // a photo: the colour first, the decoded image once it has loaded
    engine.mock.nextOpenFile = { name: 'felt.png', bytes: new Uint8Array([0x89, 0x50, 0x4e, 0x47, 1, 2, 3]) };
    expect(await pickFabricImage(c, [a.id])).toBe(true);
    await c.settled();
    await waitFor(() => expect(calls.at(-1)?.[0].image).toBe(bitmap));
    // moving the object fetches its outline again
    await c.updateObjects([a.id], (o) => ({ ...o, transform: [1, 0, 0, 1, 15, 0] }), 'move');
    await c.settled();
    await waitFor(() => expect(Array.from(calls.at(-1)![0].rings[0])[0]).toBeCloseTo(outline.points[0].x + 15));
    // flat again: nothing
    store.setState({ renderMode: 'flat' });
    expect(calls.at(-1)).toBeNull();
    // the simulator with realistic thread shows it from the placement stop on
    c.openSimulator(true);
    await c.loadSimObjects();
    await waitFor(() => expect(calls.at(-1)?.[0]?.fromCommand).toBeGreaterThan(0));
    const data = c.simData()!;
    expect(data.decoded.kind[calls.at(-1)![0].fromCommand!]).toBe(CMD_STOP);
    expect(currentFabricPieces(c)[0].fromCommand).toBe(calls.at(-1)![0].fromCommand);
    // simulator without realistic thread: none
    store.setState({ simulator: { ...store.getState().simulator, realistic: false } });
    expect(calls.at(-1)).toBeNull();
    // no fabric: none
    store.setState({ renderMode: 'realistic' });
    await setFabric(c, [a.id], null);
    await c.settled();
    await waitFor(() => expect(calls.at(-1)).toBeNull());
    expect(d().objects[0].stitch).not.toHaveProperty('fabric');
    off();
  });

  it('the canvas renderer switches with View ▸ Realistic (no SVG fabric layer any more)', async () => {
    made.length = 0;
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, design: designWith([applique('Patch', -10, { color: '#2a9d8f' })]) });
    render(createElement(KasnakApp, { engine }));
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    const canvasRenderer = () => made.find((m) => m.calls.some(([n]) => n === 'setFabrics'))!;
    await waitFor(() => expect(canvasRenderer()).toBeTruthy());
    const lastFabrics = () => canvasRenderer().calls.filter(([n]) => n === 'setFabrics').at(-1)![1][0] as FabricPiece[] | null;
    expect(lastFabrics()).toBeNull();
    fireEvent.keyDown(window, { key: 't', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(lastFabrics()?.length).toBe(1));
    expect(lastFabrics()![0].color).toBe('#2a9d8f');
    expect(document.querySelector('.k-decor-fabric-piece')).toBeNull();
    fireEvent.keyDown(window, { key: 't', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(lastFabrics()).toBeNull());
  });
});

describe('sew-out video (D-41)', () => {
  it('passes the fabric pieces to its renderer right after the pattern', async () => {
    made.length = 0;
    // a browser with canvas capture and MediaRecorder (jsdom has neither)
    const fakeCtx = new Proxy({}, { get: () => () => undefined, set: () => true });
    const getContext = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = ((type: string) => (type === '2d' ? fakeCtx : null)) as unknown as typeof getContext;
    (HTMLCanvasElement.prototype as unknown as { captureStream: () => unknown }).captureStream = () => ({ getVideoTracks: () => [], getTracks: () => [] });
    class FakeRecorder {
      state = 'inactive';
      onstop: (() => void) | null = null;
      ondataavailable: ((e: { data: Blob }) => void) | null = null;
      static isTypeSupported() {
        return true;
      }
      start() {
        this.state = 'recording';
      }
      stop() {
        this.state = 'inactive';
        this.onstop?.();
      }
    }
    vi.stubGlobal('MediaRecorder', FakeRecorder);
    try {
      const pieces: FabricPiece[] = [{ rings: [[0, 0, 10, 0, 10, 10]], color: '#c8102e', tileMm: 40, fromCommand: 3 }];
      const pattern = { revision: 1, buffer: encodeBuffer([{ x: 0, y: 0, kind: CMD_STITCH, block: 0 }]), threads: [{ color: '#000000', name: 'Black' }] };
      const abort = new AbortController();
      abort.abort();
      await expect(
        recordSewOut(pattern, { total: 1 } as never, null, { width: 64, height: 36, speed: 10, title: null, fabric: '#ffffff', hoop: null, realistic: true, fabrics: pieces }, () => undefined, abort.signal),
      ).rejects.toThrow(/Cancelled/);
      const names = made[0].calls.map(([n]) => n);
      expect(names.slice(0, 2)).toEqual(['setPattern', 'setFabrics']);
      expect(made[0].calls[1][1][0]).toBe(pieces);
    } finally {
      HTMLCanvasElement.prototype.getContext = getContext;
      delete (HTMLCanvasElement.prototype as unknown as { captureStream?: unknown }).captureStream;
    }
  });
});
