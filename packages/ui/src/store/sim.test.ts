// Sewing simulation (D-41): time model, timeline, events, navigation, object starts.

import { describe, expect, it } from 'vitest';
import { defaultStitch, type KObject } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine } from '../testing/mockEngine';
import { rectanglePath } from '../lib/shapes';
import { makePathObject } from '../lib/objects';
import { decodeBuffer, encodeBuffer } from '../lib/stitchBuffer';
import { blockRanges, buildTimeline, needleAt, objectRanges, progressAt, simEvents, timeAt, timeModelFor } from '../lib/sim';
import { Controller, SETTINGS } from './controller';
import { createAppStore } from './store';

async function setup(objects: KObject[] = [], machine?: string) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, ...(machine ? { [SETTINGS.machine]: machine } : {}) } });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  if (objects.length) {
    await c.addObjects(objects, 'Add');
    await c.settled();
  }
  return { engine, store, c };
}

const square = (x: number, thread: number, size = 12) => makePathObject(rectanglePath({ x, y: 0 }, { x: x + size, y: size }), thread, `Square ${x}`);

describe('time model', () => {
  it('mirrors the engine: stitches, jumps (0.2 s + 80 mm/s), trims, colour changes, stops', () => {
    const d = decodeBuffer(
      encodeBuffer([
        { x: 8, y: 6, kind: 1, block: 0 }, // jump 10 mm from the origin
        { x: 9, y: 6, kind: 0, block: 0 },
        { x: 10, y: 6, kind: 0, block: 0 },
        { x: 10, y: 6, kind: 2, block: 0 },
        { x: 10, y: 6, kind: 3, block: 0 },
        { x: 10, y: 6, kind: 4, block: 1 },
        { x: 10, y: 6, kind: 5, block: 1 },
      ]),
    );
    const home = buildTimeline(d, timeModelFor({ needles: 1 }));
    expect(home.total).toBeCloseTo(0.2 + 10 / 80 + 2 * (60 / 650) + 6 + 45 + 30, 6);
    const multi = buildTimeline(d, timeModelFor({ needles: 12 }));
    expect(multi.total).toBeCloseTo(0.2 + 10 / 80 + 2 * (60 / 900) + 2 + 5 + 30, 6);
    // time ↔ progress are inverse, fractional inside a command
    expect(timeAt(home, 1.5)).toBeCloseTo(0.2 + 10 / 80 + 0.5 * (60 / 650), 6);
    expect(progressAt(home, timeAt(home, 2.25))).toBeCloseTo(2.25, 6);
    expect(blockRanges(d).map((b) => [b.block, b.start, b.end])).toEqual([
      [0, 0, 5],
      [1, 5, 7],
    ]);
    expect(simEvents(d).map((e) => e.kind)).toEqual(['trim', 'color', 'stop']);
    // the needle moves along the stitch being sewn (renderer's needleState)
    expect(needleAt(d, 1.5)).toEqual({ x: 8.5, y: 6 });
    expect(needleAt(d, 4)).toEqual({ x: 10, y: 6 });
  });

  it('object starts: an object sewn before one listed earlier (colour grouping) is still found', () => {
    const d = decodeBuffer(
      encodeBuffer([
        { x: 0, y: 0, kind: 0, block: 0 }, // a
        { x: 1, y: 0, kind: 0, block: 0 },
        { x: 5, y: 0, kind: 0, block: 0 }, // c: listed last, sewn second
        { x: 6, y: 0, kind: 0, block: 0 },
        { x: 9, y: 0, kind: 0, block: 1 }, // b
        { x: 10, y: 0, kind: 0, block: 1 },
      ]),
    );
    const objs = [
      { id: 'a', first: { x: 0, y: 0 } },
      { id: 'b', first: { x: 9, y: 0 } },
      { id: 'c', first: { x: 5, y: 0 } },
    ];
    expect(objectRanges(d, objs).map((r) => [r.id, r.start])).toEqual([
      ['a', 0],
      ['c', 2],
      ['b', 4],
    ]);
  });

  it('the simulated total equals stats().estimated_seconds (within 1 %)', async () => {
    const { store, c } = await setup([square(0, 0), square(30, 2), square(60, 0)], 'generic-dst');
    const total = c.simData()!.timeline.total;
    const est = store.getState().stats!.estimated_seconds;
    expect(Math.abs(total - est) / est).toBeLessThan(0.01);
    c.dispose();
  });
});

describe('playback', () => {
  it('pauses at colour changes with Continue; auto-continue runs through; trims flash', async () => {
    const { store, c } = await setup([square(0, 0), square(40, 2)]);
    c.openSimulator();
    c.simTogglePlay();
    const d = c.simData()!;
    const color = d.events.find((e) => e.kind === 'color')!;
    c.simAdvance(10_000); // far beyond the colour change
    let sim = store.getState().simulator;
    expect(sim.event).toEqual({ kind: 'color', index: color.index });
    expect(sim.progress).toBe(color.index);
    expect(sim.playing).toBe(false);
    expect(store.getState().simFlash).not.toBeNull(); // the trim before the colour change
    c.simTogglePlay(); // Continue
    sim = store.getState().simulator;
    expect(sim.event).toBeNull();
    expect(sim.progress).toBe(color.index + 1);
    c.simAdvance(10_000);
    expect(store.getState().simulator.progress).toBe(d.decoded.count);
    expect(store.getState().simulator.playing).toBe(false);
    // auto-continue: straight through
    c.simSeek(0);
    store.setState({ simulator: { ...store.getState().simulator, autoContinue: true } });
    c.simTogglePlay();
    c.simAdvance(10_000);
    expect(store.getState().simulator.event).toBeNull();
    expect(store.getState().simulator.progress).toBe(d.decoded.count);
    c.dispose();
  });

  it('×1 is machine time: one second of playback sews one second of stitches', async () => {
    const { store, c } = await setup([square(0, 0, 30)]);
    c.openSimulator();
    store.setState({ simulator: { ...store.getState().simulator, speed: 1, playing: true } });
    const tl = c.simData()!.timeline;
    const t0 = timeAt(tl, store.getState().simulator.progress);
    const r = c.simAdvance(1);
    expect(timeAt(tl, store.getState().simulator.progress) - t0).toBeCloseTo(1, 6);
    expect(r.stitches).toBeGreaterThan(0);
    expect(r.stitches).toBeLessThan(12); // at most 650 / 60 needle drops per second
    c.dispose();
  });

  it('appliqué stops are events', async () => {
    const ap = { ...square(0, 0, 20), stitch: defaultStitch('applique') };
    const { store, c } = await setup([ap]);
    c.openSimulator();
    c.simTogglePlay();
    c.simAdvance(10_000);
    expect(store.getState().simulator.event?.kind).toBe('stop');
    c.dispose();
  });
});

describe('navigation', () => {
  it('steps, colours, objects, ends; object starts follow the sewing order', async () => {
    const a = square(0, 0);
    const b = square(30, 0);
    const cc = square(60, 3);
    const { store, c } = await setup([a, b, cc]);
    c.openSimulator();
    await c.loadSimObjects();
    const starts = store.getState().simObjectStarts;
    expect(starts.map((s) => s.id)).toEqual([a.id, b.id, cc.id]);
    expect(starts[0].start).toBeLessThan(starts[1].start);
    c.simStep(5);
    expect(store.getState().simulator.progress).toBe(5);
    c.simJumpObject(1);
    expect(store.getState().simulator.progress).toBe(starts[1].start);
    expect(c.simCurrentObject()).toBe(b.id);
    c.simJumpObject(-1);
    expect(store.getState().simulator.progress).toBe(starts[0].start);
    c.simJumpColor(1);
    const blocks = c.simData()!.blocks;
    expect(store.getState().simulator.progress).toBe(blocks[1].start);
    c.simJumpToObject(cc.id);
    expect(store.getState().simulator.progress).toBe(starts[2].start);
    c.simSeek(Number.MAX_SAFE_INTEGER);
    expect(store.getState().simulator.progress).toBe(c.simData()!.decoded.count);
    c.simSeek(-5);
    expect(store.getState().simulator.progress).toBe(0);
    c.dispose();
  });
});
