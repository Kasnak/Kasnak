// ui-k45 (glyphLayout): the letter handles come from the engine's `glyphLayout` (index convention
// with spaces and line breaks, placement of the shown overrides / transform from the engine's answer,
// refresh after changes with a debounce and stale answers dropped), the envelope box, and the
// probe / estimate fallback without the call.

import { describe, expect, it } from 'vitest';
import { defaultStitch, defaultTextSpec, newObject, type Affine, type Design, type GlyphPlacement, type KObject, type TextSpec } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { mockGlyphLayout, mockTextGlyphs } from '../testing/mockLettering';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { multiply, rotation, scaling, translation } from '../lib/geometry';
import { worldToScreen } from '../lib/view';
import { createTool, type CanvasPointer, type ToolContext } from '../tools';
import { isInked, letters } from './glyphs';
import { lettersOnCanvas, textShapeBox } from './layout';
import { placementDeltaToLetter, placementsOnCanvas, placementsShapeBox } from './placements';
import { createGlyphFeed, GLYPH_LAYOUT_DEBOUNCE_MS, textBox } from './glyphFeed';
import { installLettering, loadLetteringPrefs } from './install';
import { closeScratch } from './scratch';
import { presetEnvelope } from './envelope';

const text = (s: string, patch: Partial<TextSpec> = {}, m: Affine = translation(0, 0)): KObject => {
  const o = newObject({ type: 'text', ...defaultTextSpec(), text: s, ...patch }, defaultStitch('satin'), 0, 'Text');
  o.transform = m;
  return o;
};

async function setup(objects: KObject[] = [], opts: MockEngineOptions = {}) {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, objects };
  const engine = createMockEngine({ ...opts, design, settings: { [SETTINGS.firstRun]: true } });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  const uninstall = installLettering(c);
  await c.init();
  await c.settled();
  await loadLetteringPrefs(c);
  store.setState({ viewport: { width: 800, height: 600 } });
  c.setView({ centerX: 0, centerY: 0, zoom: 4 });
  const ctx: ToolContext = {
    controller: c,
    store,
    t: c.t,
    state: () => store.getState(),
    px: (n) => n / store.getState().view.zoom,
    toScreen: (p) => worldToScreen(store.getState().view, store.getState().viewport, p),
  };
  const at = (x: number, y: number, extra: Partial<CanvasPointer> = {}): CanvasPointer => ({ world: { x, y }, screen: ctx.toScreen({ x, y }), button: 0, buttons: 1, shift: false, alt: false, mod: false, ...extra });
  const obj = (id: string) => store.getState().design!.objects.find((o) => o.id === id)!;
  const calls = (name: string) => engine.mock.calls.filter((x) => x === name).length;
  const done = async () => {
    uninstall();
    await closeScratch(c);
    c.dispose();
  };
  return { engine, store, c, ctx, at, obj, calls, done };
}

async function until<T>(fn: () => T | null | undefined | false, ms = 2000): Promise<T> {
  const t0 = Date.now();
  for (;;) {
    const v = fn();
    if (v) return v;
    if (Date.now() - t0 > ms) throw new Error('timeout');
    await new Promise((r) => setTimeout(r, 3));
  }
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

type Dot = { p: { x: number; y: number }; cls: string };
const handleDots = (s: { getState: () => { toolPreview: unknown } }): Dot[] => ((s.getState().toolPreview as { dots?: Dot[] } | null)?.dots ?? []).filter((d) => d.cls.startsWith('k-letter-handle'));

describe('index convention (glyphLayout)', () => {
  it('skips spaces and line breaks like GlyphOverride.index: "A BC" → 0, 2, 3', () => {
    expect(mockGlyphLayout(text('A BC')).map((p) => p.index)).toEqual([0, 2, 3]);
    expect(mockGlyphLayout(text('AB\nC D')).map((p) => p.index)).toEqual([0, 1, 2, 4]);
    // the probe's convention: inked characters, '\n' left out
    for (const s of ['A BC', 'AB\nC D', ' X  Y ']) {
      expect(mockGlyphLayout(text(s)).map((p) => p.index)).toEqual(
        letters(s)
          .filter((l) => isInked(l.ch))
          .map((l) => l.index),
      );
    }
  });
});

describe('handles from the placements', () => {
  const close = (a: { x: number; y: number }, b: { x: number; y: number }) => {
    expect(a.x).toBeCloseTo(b.x, 6);
    expect(a.y).toBeCloseTo(b.y, 6);
  };

  it('are the engine answer for its own object, and follow other overrides / transforms exactly', () => {
    const m0 = multiply(translation(12, -7), multiply(rotation(25), scaling(1.5, 1.5)));
    const ref = text('AB C', { height_mm: 12, glyph_overrides: [{ index: 1, offset: { x: 1, y: -2 }, rotation_deg: 10, scale: 1.2, thread: null }] }, m0);
    const placements = mockGlyphLayout(ref);
    const e = { ref, placements };
    // the ref itself: the engine's numbers
    const own = placementsOnCanvas(e, ref);
    expect(own.map((h) => h.index)).toEqual([0, 1, 3]);
    own.forEach((h, i) => {
      close(h.centre, placements[i].centre);
      close(h.base, placements[i].base);
      expect(h.angle).toBeCloseTo(placements[i].angle_deg, 6);
    });
    expect(own.map((h) => h.ch)).toEqual(['A', 'B', 'C']);
    // other overrides and another (mirrored, non-uniform) transform: same as the analytical model
    const m1 = multiply(translation(-30, 5), multiply(rotation(-40), scaling(-1.2, 0.8)));
    const shown: KObject = {
      ...ref,
      transform: m1,
      shape: { ...(ref.shape as TextSpec), type: 'text', glyph_overrides: [{ index: 0, offset: { x: -2, y: 1.5 }, rotation_deg: -30, scale: 0.7, thread: null }, { index: 3, offset: { x: 0, y: 0 }, rotation_deg: 45, scale: 1.6, thread: null }] },
    };
    const want = lettersOnCanvas(shown, mockTextGlyphs(shown.shape as TextSpec).map((g) => g.geom));
    const got = placementsOnCanvas(e, shown);
    expect(got).toHaveLength(want.length);
    got.forEach((h, i) => {
      expect(h.index).toBe(want[i].index);
      close(h.centre, want[i].centre);
      close(h.base, want[i].base);
      h.corners.forEach((p, k) => close(p, want[i].corners[k]));
      expect(((h.angle - want[i].angle + 540) % 360) - 180).toBeCloseTo(0, 6);
    });
    // a world drag in the letter's baseline frame (the override offset), like the probe's
    const d = placementDeltaToLetter(e, shown, 3, { x: 3, y: -1 });
    const back = { x: m1[0] * d.x + m1[2] * d.y, y: m1[1] * d.x + m1[3] * d.y };
    close(back, { x: 3, y: -1 });
  });

  it('wait for the next answer when the letters themselves changed', () => {
    const ref = text('ABC');
    const e = { ref, placements: mockGlyphLayout(ref) };
    expect(placementsOnCanvas(e, { ...ref, shape: { ...(ref.shape as TextSpec), type: 'text', text: 'ABCD' } })).toEqual([]);
    expect(placementsOnCanvas(e, { ...ref, shape: { ...(ref.shape as TextSpec), type: 'text', baseline: { type: 'arc', radius: 30, clockwise: true } } })).toEqual([]);
    expect(placementsOnCanvas(e, { ...ref, envelope: presetEnvelope('arch_up') })).toEqual([]);
  });

  it('give the envelope box of a text without asking the scratch document', async () => {
    const t = text('ARCH', { height_mm: 10, glyph_overrides: [{ index: 2, offset: { x: 0, y: -3 }, rotation_deg: 15, scale: 1.3, thread: null }] }, translation(5, 40));
    const { c, engine, done } = await setup([t]);
    const docs = engine.mock.documents().length;
    const box = (await textBox(c, t))!;
    const want = textShapeBox(t.shape as TextSpec, mockTextGlyphs(t.shape as TextSpec).map((g) => g.geom))!;
    expect(box.min.x).toBeCloseTo(want.min.x, 6);
    expect(box.min.y).toBeCloseTo(want.min.y, 6);
    expect(box.max.x).toBeCloseTo(want.max.x, 6);
    expect(box.max.y).toBeCloseTo(want.max.y, 6);
    expect(engine.mock.documents().length).toBe(docs);
    expect(placementsShapeBox({ ref: t, placements: [] })).toBeNull();
    await done();
  });
});

describe('letters tool with glyphLayout', () => {
  async function lettersTool(o: KObject, opts: MockEngineOptions = {}) {
    const s = await setup([o], opts);
    s.c.select([o.id]);
    await s.c.settled();
    s.c.setTool('letters');
    const tool = createTool('letters', s.ctx);
    tool.activate?.();
    await until(() => handleDots(s.store).length > 0);
    return { ...s, tool };
  }

  it('places the handles from the engine (no probe), steps over a space, maps a drag to the letter index', async () => {
    const t = text('A BC', { height_mm: 10 }, rotation(90));
    const { tool, store, engine, obj, at, c, calls, done } = await lettersTool(t);
    expect(calls('glyphLayout')).toBe(1);
    expect(engine.mock.documents()).toHaveLength(1); // no scratch document: the probe was not used
    const placements = mockGlyphLayout(t);
    const dots = handleDots(store);
    expect(dots).toHaveLength(3);
    dots.forEach((d, i) => {
      expect(d.p.x).toBeCloseTo(placements[i].centre.x, 6);
      expect(d.p.y).toBeCloseTo(placements[i].centre.y, 6);
    });
    // Tab: letters 0, 2, 3 (the space has no handle)
    const sel = () => store.getState().lettering.letterSel?.indices;
    for (const want of [[0], [2], [3], [0]]) {
      tool.key!(new KeyboardEvent('keydown', { key: 'Tab' }));
      expect(sel()).toEqual(want);
    }
    // drag 'B' (index 2) down by 4 mm on screen: the text is turned 90°, so 4 mm along its baseline
    const b = placements[1].centre;
    tool.down!(at(b.x, b.y));
    tool.move!(at(b.x, b.y + 2));
    tool.move!(at(b.x, b.y + 4));
    // the handle follows the drag before anything is committed (no engine call per frame)
    const during = handleDots(store).find((d) => d.cls.includes('selected'))!;
    expect(during.p.y).toBeCloseTo(b.y + 4, 6);
    expect(calls('glyphLayout')).toBe(1);
    tool.up!(at(b.x, b.y + 4, { buttons: 0 }));
    await c.settled();
    const g = (obj(t.id).shape as TextSpec).glyph_overrides!;
    expect(g).toHaveLength(1);
    expect(g[0].index).toBe(2);
    expect(g[0].offset.x).toBeCloseTo(4, 6);
    expect(g[0].offset.y).toBeCloseTo(0, 6);
    // refreshed once after the commit (debounced), the handle stays where it was dropped
    await until(() => calls('glyphLayout') === 2);
    await wait(GLYPH_LAYOUT_DEBOUNCE_MS + 20);
    expect(calls('glyphLayout')).toBe(2);
    const after = handleDots(store).find((d) => d.cls.includes('selected'))!;
    expect(after.p.x).toBeCloseTo(b.x, 6);
    expect(after.p.y).toBeCloseTo(b.y + 4, 6);
    tool.dispose?.();
    await done();
  });

  it('falls back to the probe without glyphLayout, and when the engine cannot lay the text out', async () => {
    const t = text('A BC', { height_mm: 10 });
    const a = await lettersTool(t, { glyphLayout: false });
    expect(a.calls('glyphLayout')).toBe(0);
    expect(a.engine.mock.documents().length).toBeGreaterThan(1); // measured in a scratch document
    const probeDots = handleDots(a.store).map((d) => d.p);
    expect(probeDots).toHaveLength(3);
    a.tool.dispose?.();
    await a.done();
    // an engine that refuses: the probe takes over for that version
    const t2 = text('A BC', { height_mm: 10 });
    const s = await setup([t2]);
    s.engine.glyphLayout = async () => {
      throw new Error('missing font');
    };
    s.c.select([t2.id]);
    await s.c.settled();
    const tool = createTool('letters', s.ctx);
    tool.activate?.();
    await until(() => handleDots(s.store).length === 3);
    handleDots(s.store).forEach((d, i) => {
      expect(d.p.x).toBeCloseTo(probeDots[i].x, 6);
      expect(d.p.y).toBeCloseTo(probeDots[i].y, 6);
    });
    tool.dispose?.();
    await s.done();
  });
});

describe('glyph feed (refresh, debounce, stale answers)', () => {
  it('asks once per pause and drops answers for an object no longer followed', async () => {
    const a = text('AB');
    const b = text('XYZ', {}, translation(0, 30));
    const { c, engine, calls, done } = await setup([a, b]);
    const answers: string[] = [];
    const feed = createGlyphFeed(c, { answer: (e) => answers.push(`${e.ref.id}:${e.placements.length}`), error: () => answers.push('error') });
    feed.follow(a);
    await until(() => answers.length === 1);
    expect(answers).toEqual([`${a.id}:2`]);
    // quick changes of the same object: one request after the pause, for the newest version
    const versions = [0.5, 1, 1.5, 2].map((x): KObject => ({ ...a, transform: translation(x, 0) }));
    for (const v of versions) feed.follow(v);
    expect(calls('glyphLayout')).toBe(1);
    await wait(GLYPH_LAYOUT_DEBOUNCE_MS + 30);
    expect(calls('glyphLayout')).toBe(2);
    expect(feed.current(a.id)!.ref).toBe(versions[3]);
    // stale: an answer for `a` arriving after `b` is followed is dropped
    let release: () => void = () => undefined;
    const orig = engine.glyphLayout!.bind(engine);
    engine.glyphLayout = (id: string) =>
      new Promise<GlyphPlacement[]>((resolve, reject) => {
        release = () => void orig(id).then(resolve, reject);
      });
    feed.follow({ ...a, transform: translation(3, 0) });
    await wait(GLYPH_LAYOUT_DEBOUNCE_MS + 10);
    const slow = release;
    engine.glyphLayout = orig;
    feed.follow(b);
    slow();
    await until(() => answers.length === 3);
    expect(answers.slice(1)).toEqual([`${a.id}:2`, `${b.id}:3`]);
    expect(feed.current(a.id)).toBeNull();
    expect(feed.current(b.id)!.ref).toBe(b);
    feed.dispose();
    await done();
  });
});

describe('measured (D-47)', () => {
  it('handles for a 200-letter text cost little per drag frame', () => {
    const s = 'Kasnak embroidery '.repeat(12).slice(0, 200);
    const ref = text(s, { height_mm: 8 }, multiply(translation(5, 5), rotation(10)));
    const e = { ref, placements: mockGlyphLayout(ref) };
    const geoms = mockTextGlyphs(ref.shape as TextSpec).map((g) => g.geom);
    let k = 0;
    const frame = (): KObject => ({ ...ref, shape: { ...(ref.shape as TextSpec), type: 'text', glyph_overrides: [{ index: 3, offset: { x: (k++ % 50) * 0.1, y: 0 }, rotation_deg: 0, scale: 1, thread: null }] } });
    const time = (fn: () => void, n = 100) => {
      const t0 = performance.now();
      for (let i = 0; i < n; i++) fn();
      return (performance.now() - t0) / n;
    };
    placementsOnCanvas(e, frame());
    const engineMs = time(() => placementsOnCanvas(e, frame()));
    const probeMs = time(() => lettersOnCanvas(frame(), geoms));
    expect(engineMs).toBeLessThan(4);
    if ((globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env?.K45_TIMING) console.log(`letters: ${engineMs.toFixed(3)} ms per frame from placements, ${probeMs.toFixed(3)} ms from the probe model (${e.placements.length} letters)`);
  });
});
