// ui-k45 (glyphLayout / hooping preview): the engine's live plan while a hoop is dragged or the
// overlap previewed (`hoopingPlan(preview)`: throttled, newest wins, stale answers dropped, reused
// after the drop, UI estimate as fallback), the plan's registration marks (`marks_in` / `marks_out`),
// one hooping's own stream (`hoopingPattern`, placed from hoop coordinates) for the canvas and the
// simulator, and warming the planner.

import { describe, expect, it } from 'vitest';
import type { Design, Hoop, Hooping, HoopingPlan, HoopingSettings, KObject, Point } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { polylinesToSvg } from '../lib/bezier';
import { CMD_STITCH, decodeBuffer, encodeBuffer, type DecodedStitches } from '../lib/stitchBuffer';
import { hoopingFrame, matchMarks, toWorld } from './geometry';
import { autoLayoutHoopings, commitHoopingSettings, moveHoopingTo, previewHoopingSettings, simulateHooping, viewHooping } from './commands';
import { currentPlan, installPlanSync, installPreviewPlan, shownEnginePlan, warmHoopingPlan } from './plan';
import { installHoopingView, placeHoopingPattern } from './view';
import { hoopingStore } from './state';

const hoop100: Hoop = { id: '100x100', name: '100 × 100 mm', width: 100, height: 100 };
const hoop200: Hoop = { id: '200x200', name: '200 × 200 mm', width: 200, height: 200 };
const sq = (x0: number, y0: number, x1: number, y1: number, thread = 0, name = 'Square'): KObject => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), thread, name);

function wideDesign(patch: Partial<Design> = {}): Design {
  const base = createMockEngine().mock.getDesign();
  return { ...base, objects: [sq(0, 0, 80, 60, 0, 'Left'), sq(150, 0, 230, 60, 1, 'Right')], ...patch };
}

async function setup(design: Design = wideDesign(), opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ ...opts, design, settings: { [SETTINGS.firstRun]: true } });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  const settle = async () => {
    await c.settled();
    await c.settled();
  };
  const st = hoopingStore(c);
  const tab = () => store.getState().activeTab;
  const previews = () => engine.mock.hoopingPlanPreviews.filter((p) => p !== null);
  const docPlanCalls = () => engine.mock.hoopingPlanPreviews.filter((p) => p === null).length;
  return { engine, store, c, settle, st, tab, previews, docPlanCalls, d: () => engine.mock.getDesign() };
}

async function until(cond: () => boolean, ms = 3000): Promise<void> {
  const t0 = Date.now();
  while (!cond()) {
    if (Date.now() - t0 > ms) throw new Error('timeout');
    await new Promise((r) => setTimeout(r, 2));
  }
}

const flush = () => new Promise((r) => setTimeout(r, 5));
const stitchCount = (d: DecodedStitches) => [...d.kind].filter((k) => k === CMD_STITCH).length;

/** Plan sync + live preview installed, three hoopings laid out, the committed plan there. */
async function laidOut(opts: MockEngineOptions = {}) {
  const s = await setup(wideDesign(), opts);
  const stops = [installPlanSync(s.c), installPreviewPlan(s.c)];
  await autoLayoutHoopings(s.c);
  await s.settle();
  if (s.c.engine.hoopingPlan) await until(() => !!currentPlan(s.c)?.engine);
  else await until(() => !!currentPlan(s.c)?.local);
  const drag = (index: number, center: Point) => {
    const h = s.store.getState().design!.hoopings![index];
    s.st.setState({ drag: { tab: s.tab(), index, kind: 'move', hooping: { ...h, center } } });
  };
  return { ...s, drag, stop: () => stops.forEach((u) => u()) };
}

/** Hold every preview request of `hoopingPlan` until released (the document's own plan passes). */
function gateHoopingPlan(engine: ReturnType<typeof createMockEngine>) {
  const orig = engine.hoopingPlan!.bind(engine);
  const gates: (() => void)[] = [];
  const asked: { hoopings?: Hooping[]; settings?: HoopingSettings }[] = [];
  let inFlight = 0;
  let maxInFlight = 0;
  engine.hoopingPlan = (preview?: { hoopings?: Hooping[]; settings?: HoopingSettings }) => {
    if (!preview) return orig();
    asked.push(preview);
    inFlight++;
    maxInFlight = Math.max(maxInFlight, inFlight);
    return new Promise<HoopingPlan>((resolve, reject) =>
      gates.push(() => {
        inFlight--;
        orig(preview).then(resolve, reject);
      }),
    );
  };
  return { asked, release: () => gates.shift()?.(), pending: () => gates.length, maxInFlight: () => maxInFlight };
}

describe('live plan while dragging (hoopingPlan(preview))', () => {
  it('asks the engine for the dragged placement and shows its split; nothing is committed', async () => {
    const { c, st, tab, drag, previews, d, store, stop } = await laidOut();
    const before = d().hoopings!;
    const rev = store.getState().doc.revision;
    const label = store.getState().doc.undoLabel;
    const moved = { x: before[0].center.x - 300, y: before[0].center.y };
    drag(0, moved);
    await until(() => !!st.getState().preview?.plan);
    const last = previews().at(-1)!;
    expect(last.hoopings!.map((h) => h.center)).toEqual([moved, before[1].center, before[2].center]);
    expect(last.settings).toBeUndefined();
    const shown = shownEnginePlan(st.getState(), tab(), rev);
    expect(shown.live).toBe(true);
    expect(shown.plan).toBe(st.getState().preview!.plan);
    // the left square is no longer in any hooping: the engine's uncovered areas, not the estimate
    expect(shown.plan!.uncovered.length).toBeGreaterThan(0);
    expect(currentPlan(c)!.engine!.uncovered).toHaveLength(0);
    // nothing changed in the document or its history
    expect(store.getState().doc.revision).toBe(rev);
    expect(store.getState().doc.undoLabel).toBe(label);
    expect(d().hoopings).toEqual(before);
    // cancelled (Esc): the committed plan again, the live one is gone
    st.setState({ drag: null });
    expect(st.getState().preview).toBeNull();
    expect(shownEnginePlan(st.getState(), tab(), rev).plan).toBe(currentPlan(c)!.engine);
    stop();
  });

  it('throttles: one request in flight, the newest placement next, answers of an ended drag dropped', async () => {
    const { engine, st, drag, d, stop } = await laidOut();
    const gate = gateHoopingPlan(engine);
    const x0 = d().hoopings![0].center.x;
    const y0 = d().hoopings![0].center.y;
    for (let k = 1; k <= 20; k++) drag(0, { x: x0 - k, y: y0 });
    // one request in flight, for the first frame
    expect(gate.asked).toHaveLength(1);
    expect(gate.asked[0].hoopings![0].center.x).toBe(x0 - 1);
    gate.release();
    await until(() => gate.asked.length === 2);
    // the newest placement wins: the 18 frames in between were never asked
    expect(gate.asked[1].hoopings![0].center.x).toBe(x0 - 20);
    expect(gate.maxInFlight()).toBe(1);
    // the first answer is shown meanwhile (the latest known split)
    await until(() => !!st.getState().preview?.plan);
    // the drag ends while the second request runs: its answer is stale and dropped
    st.setState({ drag: null });
    gate.release();
    await flush();
    await flush();
    expect(st.getState().preview).toBeNull();
    expect(gate.asked).toHaveLength(2);
    stop();
  });

  it('after the drop the live answer is the committed plan (one undo step, no second engine call)', async () => {
    const { c, engine, st, drag, d, docPlanCalls, previews, settle, stop } = await laidOut();
    const h0 = d().hoopings![0];
    const moved = { x: h0.center.x - 12.5, y: h0.center.y + 4 };
    drag(0, moved);
    await until(() => !!st.getState().preview?.plan);
    const live = st.getState().preview!.plan;
    const asked = previews().length;
    const docCalls = docPlanCalls();
    // the overlay commits on pointer up, then ends the drag
    await moveHoopingTo(c, 0, moved);
    st.setState({ drag: null });
    await settle();
    expect(d().hoopings![0].center.x).toBeCloseTo(moved.x, 2);
    expect(d().hoopings![0].center.y).toBeCloseTo(moved.y, 2);
    expect((await engine.state()).undoLabel).toBe('k:hooping.cmd.move');
    expect(currentPlan(c)!.engine).toBe(live);
    expect(docPlanCalls()).toBe(docCalls);
    expect(previews()).toHaveLength(asked);
    expect(st.getState().preview).toBeNull();
    stop();
  });

  it('overlap slider: the previewed settings are planned live, the commit is one step', async () => {
    const { c, engine, st, d, previews, settle, store, tab, stop } = await laidOut();
    const rev = store.getState().doc.revision;
    previewHoopingSettings(c, { overlap: 7 });
    await until(() => !!st.getState().preview?.plan);
    const last = previews().at(-1)!;
    expect(last.settings!.overlap).toBe(7);
    expect(last.hoopings).toBeUndefined();
    expect(d().settings.hooping?.overlap ?? 2).toBe(2);
    expect(store.getState().doc.revision).toBe(rev);
    expect(shownEnginePlan(st.getState(), tab(), rev).live).toBe(true);
    const live = st.getState().preview!.plan;
    await commitHoopingSettings(c, { overlap: 7 });
    await settle();
    expect(d().settings.hooping!.overlap).toBe(7);
    expect((await engine.state()).undoLabel).toBe('k:hooping.cmd.settings');
    expect(st.getState().settingsDraft).toBeNull();
    expect(currentPlan(c)!.engine).toBe(live);
    stop();
  });

  it('falls back to the UI estimate without hoopingPlan', async () => {
    const { c, st, drag, d, tab, store, stop } = await laidOut({ hooping: false });
    const h0 = d().hoopings![0];
    drag(0, { x: h0.center.x - 300, y: h0.center.y });
    await flush();
    expect(st.getState().preview).toBeNull();
    const shown = shownEnginePlan(st.getState(), tab(), store.getState().doc.revision);
    expect(shown).toEqual({ plan: null, live: true });
    // the estimate is what the canvas and the panel show
    expect(currentPlan(c)!.local!.stitches).toHaveLength(3);
    stop();
  });

  it('costs little per drag frame (D-47)', async () => {
    const { engine, st, drag, d, stop } = await laidOut();
    const orig = engine.hoopingPlan!.bind(engine);
    // answers never come: only the UI's own work per frame is measured
    engine.hoopingPlan = (p?: { hoopings?: Hooping[]; settings?: HoopingSettings }) => (p ? new Promise<HoopingPlan>(() => undefined) : orig());
    const h0 = d().hoopings![0];
    const frames = 500;
    const t0 = performance.now();
    for (let k = 1; k <= frames; k++) drag(0, { x: h0.center.x - k * 0.1, y: h0.center.y });
    const perFrame = (performance.now() - t0) / frames;
    expect(perFrame).toBeLessThan(1);
    // applying an answer: the parts drawn from the live plan
    engine.hoopingPlan = orig;
    st.setState({ drag: null });
    const plan = (await orig({ hoopings: d().hoopings })) as HoopingPlan;
    const t1 = performance.now();
    for (let k = 0; k < 50; k++) {
      plan.hoopings.forEach((p) => polylinesToSvg(p.outlines));
      polylinesToSvg(plan.uncovered);
    }
    const perAnswer = (performance.now() - t1) / 50;
    expect(perAnswer).toBeLessThan(5);
    if ((globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env?.K45_TIMING) console.log(`hooping preview: ${perFrame.toFixed(4)} ms per drag frame, ${perAnswer.toFixed(3)} ms per answer`);
    stop();
  });
});

describe("one hooping's own stream (hoopingPattern)", () => {
  it('places a stream in hoop coordinates by the centre and rotation of the hooping (30°, numerically)', () => {
    const records = [
      { x: 10, y: 5, kind: 0, block: 0 },
      { x: 0, y: 0, kind: 1, block: 1 },
      { x: -20, y: 12.5, kind: 0, block: 1 },
    ];
    const p = { revision: 3, buffer: encodeBuffer(records), threads: [] };
    const placed = placeHoopingPattern(p, { center: { x: 100, y: 50 }, rotation_deg: 30 });
    const out = decodeBuffer(placed.buffer);
    // x' = cx + cos·x − sin·y, y' = cy + sin·x + cos·y (clockwise, Y down)
    expect(out.x[0]).toBeCloseTo(100 + 8.660254 - 2.5, 4);
    expect(out.y[0]).toBeCloseTo(50 + 5 + 4.330127, 4);
    expect(out.x[1]).toBeCloseTo(100, 5);
    expect(out.y[1]).toBeCloseTo(50, 5);
    expect(out.x[2]).toBeCloseTo(100 - 17.320508 - 6.25, 4);
    expect(out.y[2]).toBeCloseTo(50 - 10 + 10.825318, 4);
    expect([...out.kind]).toEqual([0, 1, 0]);
    expect([...out.block]).toEqual([0, 1, 1]);
    // the source is untouched
    expect(decodeBuffer(p.buffer).x[0]).toBeCloseTo(10, 5);
  });

  it('sew-out preview of a rotated hooping: the engine stream placed on the design, in the simulator', async () => {
    const h: Hooping = { id: 'turned', name: '', hoop: { ...hoop200 }, center: { x: 30, y: 20 }, rotation_deg: 30 };
    const { c, engine, store } = await setup(wideDesign({ objects: [sq(0, 0, 60, 40)], hoopings: [h] }));
    const stops = [installPlanSync(c), installHoopingView(c)];
    simulateHooping(c, 0);
    await until(() => store.getState().simPattern !== null);
    const s = store.getState();
    expect(s.simulator.open).toBe(true);
    expect(s.previewPattern).toBe(s.simPattern);
    expect(engine.mock.calls).toContain('hoopingPattern');
    // the simulator's timeline is the hooping's own stream
    const placed = decodeBuffer(s.simPattern!.buffer);
    expect(c.simData()!.decoded.count).toBe(placed.count);
    // every command is the engine's (hoop coordinates) turned by 30° and moved to the centre
    const raw = decodeBuffer((await engine.hoopingPattern!(0)).buffer);
    expect(placed.count).toBe(raw.count);
    const f = hoopingFrame(h);
    for (let i = 0; i < raw.count; i += Math.max(1, Math.floor(raw.count / 40))) {
      const w = toWorld(f, raw.x[i], raw.y[i]);
      expect(placed.x[i]).toBeCloseTo(w.x, 3);
      expect(placed.y[i]).toBeCloseTo(w.y, 3);
    }
    const i = [...raw.kind].indexOf(CMD_STITCH);
    expect(placed.x[i]).toBeCloseTo(30 + Math.cos(Math.PI / 6) * raw.x[i] - Math.sin(Math.PI / 6) * raw.y[i], 3);
    expect(placed.y[i]).toBeCloseTo(20 + Math.sin(Math.PI / 6) * raw.x[i] + Math.cos(Math.PI / 6) * raw.y[i], 3);
    // the design's stitches are all there, where the design has them (plus the basting box)
    const all = decodeBuffer(s.pattern!.buffer);
    // (float32 both ways: compared within 0.001 mm through a 0.1 mm grid)
    const cells = new Map<string, number[]>();
    const cell = (x: number, y: number) => `${Math.floor(x * 10)},${Math.floor(y * 10)}`;
    for (let k = 0; k < placed.count; k++) {
      if (placed.kind[k] !== CMD_STITCH) continue;
      const key = cell(placed.x[k], placed.y[k]);
      cells.set(key, [...(cells.get(key) ?? []), k]);
    }
    const near = (x: number, y: number) => {
      for (let dx = -1; dx <= 1; dx++)
        for (let dy = -1; dy <= 1; dy++)
          for (const k of cells.get(cell(x + dx * 0.1, y + dy * 0.1)) ?? []) if (Math.abs(placed.x[k] - x) < 1e-3 && Math.abs(placed.y[k] - y) < 1e-3) return true;
      return false;
    };
    let missing = 0;
    for (let k = 0; k < all.count; k++) if (all.kind[k] === CMD_STITCH && !near(all.x[k], all.y[k])) missing++;
    expect(missing).toBe(0);
    expect(stitchCount(placed)).toBeGreaterThan(stitchCount(all));
    // show all again: both patterns go
    viewHooping(c, null);
    await until(() => store.getState().simPattern === null && store.getState().previewPattern === null);
    stops.forEach((u) => u());
  });

  it('a later hooping starts with its registration marks; the view filters without hoopingPattern', async () => {
    const two: Hooping[] = [
      { id: 'a', name: '', hoop: { ...hoop100 }, center: { x: 40, y: 30 }, rotation_deg: 0 },
      { id: 'b', name: '', hoop: { ...hoop100 }, center: { x: 120, y: 30 }, rotation_deg: 0 },
    ];
    const design = wideDesign({ objects: [sq(0, 0, 150, 60)], hoopings: two });
    const { c, engine, store } = await setup(design);
    const stops = [installPlanSync(c), installHoopingView(c)];
    viewHooping(c, 1);
    await until(() => store.getState().simPattern !== null);
    const placed = decodeBuffer(store.getState().simPattern!.buffer);
    // first stitches: a crosshair on the overlap of the two fields (x between 70 and 90)
    const first = [...placed.kind].indexOf(CMD_STITCH);
    expect(placed.x[first]).toBeGreaterThan(65);
    expect(placed.x[first]).toBeLessThan(95);
    stops.forEach((u) => u());
    void engine;
    // without the call: the filtered design stream (same command count), no simulator pattern
    const fb = await setup(design, { hoopingPattern: false });
    const stops2 = [installPlanSync(fb.c), installHoopingView(fb.c)];
    viewHooping(fb.c, 1);
    await until(() => fb.store.getState().previewPattern !== null);
    expect(fb.store.getState().simPattern).toBeNull();
    expect(decodeBuffer(fb.store.getState().previewPattern!.buffer).count).toBe(decodeBuffer(fb.store.getState().pattern!.buffer).count);
    expect(fb.engine.mock.calls).not.toContain('hoopingPattern');
    stops2.forEach((u) => u());
  });
});

describe('registration marks in the plan (marks_in / marks_out)', () => {
  const two: Hooping[] = [
    { id: 'a', name: '', hoop: { ...hoop100 }, center: { x: 40, y: 30 }, rotation_deg: 0 },
    { id: 'b', name: '', hoop: { ...hoop100 }, center: { x: 120, y: 30 }, rotation_deg: 0 },
  ];

  it('the later hooping sews them first, the earlier one last; off with registration_marks', async () => {
    const { engine } = await setup(wideDesign({ objects: [sq(0, 0, 150, 60)], hoopings: two }));
    const plan = await engine.hoopingPlan!();
    const [a, b] = plan.hoopings;
    expect(a.marks_in ?? []).toEqual([]);
    expect(b.marks_in).toHaveLength(2);
    // crosshairs on the middle line of the 70…90 mm overlap, in design mm
    for (const m of b.marks_in!) expect(m.x).toBeCloseTo(80, 6);
    expect(a.marks_out).toEqual(b.marks_in);
    expect(b.marks_out ?? []).toEqual([]);
    // the stream of hooping b starts with a crosshair round its first mark (placed back on the design)
    const raw = decodeBuffer((await engine.hoopingPattern!(1)).buffer);
    const placed = decodeBuffer(placeHoopingPattern({ revision: 0, buffer: encodeBuffer([...raw.kind].map((k, i) => ({ x: raw.x[i], y: raw.y[i], kind: k, block: raw.block[i] }))), threads: [] }, two[1]).buffer);
    const first = [...placed.kind].indexOf(CMD_STITCH);
    expect(Math.hypot(placed.x[first] - b.marks_in![0].x, placed.y[first] - b.marks_in![0].y)).toBeLessThan(5);
    const off = await engine.hoopingPlan!({ settings: { overlap: 2, prefer_edges: true, registration_marks: false, baste_each: true } });
    expect(off.hoopings.flatMap((h) => [...(h.marks_in ?? []), ...(h.marks_out ?? [])])).toEqual([]);
  });

  it('follow a drag with the live answers', async () => {
    const { c, st, tab, drag, d, store, stop } = await laidOut();
    const committed = currentPlan(c)!.engine!;
    expect(committed.hoopings[1].marks_in!.length).toBeGreaterThan(0);
    const h = d().hoopings!;
    const moved = { x: h[1].center.x, y: h[1].center.y + 6 };
    drag(1, moved);
    await until(() => !!st.getState().preview?.plan);
    const live = shownEnginePlan(st.getState(), tab(), store.getState().doc.revision).plan!;
    const want = matchMarks(hoopingFrame(h[0]), hoopingFrame({ ...h[1], center: moved }));
    expect(live.hoopings[1].marks_in).toHaveLength(want.length);
    live.hoopings[1].marks_in!.forEach((m, i) => {
      expect(m.x).toBeCloseTo(want[i].x, 6);
      expect(m.y).toBeCloseTo(want[i].y, 6);
    });
    expect(live.hoopings[1].marks_in).not.toEqual(committed.hoopings[1].marks_in);
    expect(live.hoopings[0].marks_out).toEqual(live.hoopings[1].marks_in);
    stop();
  });
});

describe('warming the planner when the panel opens', () => {
  it('plans one hoop on a design without hoopings once, and skips it when the plan was asked already', async () => {
    const { c, previews, d } = await setup();
    warmHoopingPlan(c);
    warmHoopingPlan(c);
    expect(previews()).toHaveLength(1);
    expect(previews()[0].hoopings!.map((h) => h.id)).toEqual(['warm-up']);
    expect(d().hoopings ?? []).toEqual([]);
    const laid = await laidOut();
    const n = laid.engine.mock.hoopingPlanPreviews.length;
    warmHoopingPlan(laid.c);
    expect(laid.engine.mock.hoopingPlanPreviews).toHaveLength(n);
    laid.stop();
  });
});
