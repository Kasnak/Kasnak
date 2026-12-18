// ui-lettering (K4): envelopes, letters and their adjustments, measured letter layouts, the letters
// and envelope tools, guides, convert to objects, fonts, name lists and their export — pure logic
// and the controller against the mock engine.

import { describe, expect, it } from 'vitest';
import { defaultStitch, defaultTextSpec, newObject, type Design, type FontInfo, type KObject, type TextSpec } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { mockTextGlyphs } from '../testing/mockLettering';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { boundsOfPoints, translation } from '../lib/geometry';
import { worldToScreen } from '../lib/view';
import { displayLabel } from '../app/labels';
import { decodeBuffer } from '../lib/stitchBuffer';
import { createTool, type CanvasPointer, type ToolContext } from '../tools';
import { createActions } from '../app/actions';
import { controlPoints, ENVELOPE_PRESETS, fromNormalized, identityEnvelope, isIdentityEnvelope, moveControl, presetEnvelope, shapeBox, toNormalized, unwarpBox, warpNormalized, warpPoint } from './envelope';
import { isDefaultOverride, letterSewingOrder, letterThread, letters, normalizeOverrides, overrideOf, remapOverrides, resetOverrides, withOverrides } from './glyphs';
import { clusterPolylines, combineProbes, estimateLayout, lettersOnCanvas, placeOnBaseline, probeSpacings, probeSpec, readProbe, textShapeBox } from './layout';
import { measureLayout, previewText, probeLayout } from './probe';
import { addRow, cellText, moveRow, normalizedRoster, parseTable, pasteTable, placeholders, removeRows, rosterColumns, rowPreviewCommand, setCell, storedRoster } from './roster';
import { crc32, createZip, uniqueNames } from './zip';
import { addMyFont, applyFont, charGroup, fontCategory, fontFromKey, fontKey, loadFontInfo, markNewText, sizeStatus, smallFontForNewText, toggleFavourite } from './fonts';
import { canConvertText, convertTextToObjects, exportRoster, resetLetters, saveRoster, setEnvelope, setPlaceholder, toggleGuide } from './commands';
import { installLettering, loadLetteringPrefs } from './install';
import { LETTERING_SETTINGS, fromBase64, sanitizeFavourites, sanitizeMyFonts, toBase64 } from './state';
import { closeScratch, scratchOutlines } from './scratch';
// ui-fn (hooping/roster/font): the name list and the font wizard open in the function panel
import { FONT_WIZARD_FN, ROSTER_FN, openFontWizard } from './functions';
import { closeFunctionPanel, isFunctionPanelOpen } from '../functions/functionPanel';

const text = (s: string, patch: Partial<TextSpec> = {}, x = 0, y = 0): KObject => {
  const o = newObject({ type: 'text', ...defaultTextSpec(), text: s, ...patch }, defaultStitch('satin'), 0, 'Text');
  o.transform = translation(x, y);
  return o;
};
const square = (x = 0, size = 20) => makePathObject(rectanglePath({ x, y: 0 }, { x: x + size, y: size }), 0, `Square ${x}`);

async function setup(objects: KObject[] = [], opts: MockEngineOptions = {}, patch: Partial<Design> = {}) {
  const base = createMockEngine().mock.getDesign();
  const engine = createMockEngine({ ...opts, design: { ...base, objects, ...patch }, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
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
  const label = () => displayLabel(c.t, store.getState().doc.undoLabel);
  const applies = () => engine.mock.calls.filter((x) => x === 'apply').length;
  const done = async () => {
    uninstall();
    await closeScratch(c);
    c.dispose();
  };
  return { engine, store, c, ctx, at, obj, label, applies, done };
}

/** Wait until `fn` returns something truthy (async engine work). */
async function until<T>(fn: () => T | null | undefined | false, ms = 2000): Promise<T> {
  const t0 = Date.now();
  for (;;) {
    const v = fn();
    if (v) return v;
    if (Date.now() - t0 > ms) throw new Error('timeout');
    await new Promise((r) => setTimeout(r, 5));
  }
}

// ----- envelopes ------------------------------------------------------------------------------------

describe('envelopes (LT-11, AR-21)', () => {
  it('the identity envelope maps the box onto itself; presets are not the identity', () => {
    const id = identityEnvelope();
    expect(isIdentityEnvelope(id)).toBe(true);
    const box = { min: { x: -10, y: -5 }, max: { x: 30, y: 15 } };
    for (const p of [{ x: -10, y: -5 }, { x: 30, y: 15 }, { x: 4, y: 7 }]) {
      const q = warpPoint(id, box, p);
      expect(q.x).toBeCloseTo(p.x, 9);
      expect(q.y).toBeCloseTo(p.y, 9);
    }
    for (const p of ENVELOPE_PRESETS) expect(isIdentityEnvelope(presetEnvelope(p.id)), p.id).toBe(false);
    expect(presetEnvelope('nope')).toBeNull();
  });

  it('arch up raises the middle and keeps the thickness', () => {
    const env = presetEnvelope('arch_up')!;
    const topMid = warpNormalized(env, 0.5, 0);
    const topEnd = warpNormalized(env, 0, 0);
    expect(topMid.y).toBeCloseTo(0, 9);
    expect(topEnd.y).toBeCloseTo(0.3, 9);
    const botMid = warpNormalized(env, 0.5, 1);
    expect(botMid.y - topMid.y).toBeCloseTo(0.7, 9);
    expect(warpNormalized(env, 0, 1).y - topEnd.y).toBeCloseTo(0.7, 9);
  });

  it('moves control points (with the mirror partner) and maps to / from the box', () => {
    const env = moveControl(identityEnvelope(), 1, { x: 0.3, y: -0.4 }, true);
    expect(env.top[1]).toEqual({ x: 0.3, y: -0.4 });
    expect(env.top[2]).toEqual({ x: 0.7, y: -0.4 });
    expect(env.preset).toBe('custom');
    const b = moveControl(identityEnvelope(), 4, { x: 0, y: 1.2 }, true);
    expect(b.bottom[0]).toEqual({ x: 0, y: 1.2 });
    expect(b.bottom[3]).toEqual({ x: 1, y: 1.2 });
    const box = { min: { x: 0, y: 0 }, max: { x: 40, y: 10 } };
    expect(toNormalized(box, fromNormalized(box, { x: 0.25, y: 0.5 }))).toEqual({ x: 0.25, y: 0.5 });
    const pts = controlPoints(identityEnvelope(), box, [2, 0, 0, 2, 5, 5]);
    expect(pts[0]).toEqual({ x: 5, y: 5 });
    expect(pts[7]).toEqual({ x: 85, y: 25 });
  });

  it('recovers the un-warped box from a warped one', () => {
    const env = presetEnvelope('perspective')!;
    const box = { min: { x: -20, y: -8 }, max: { x: 20, y: 2 } };
    const warped = boundsOfPoints([0, 0.5, 1].flatMap((u) => [0, 1].map((v) => warpPoint(env, box, { x: box.min.x + u * 40, y: box.min.y + v * 10 }))))!;
    const back = unwarpBox(env, warped);
    expect(back.min.x).toBeCloseTo(box.min.x, 6);
    expect(back.max.y).toBeCloseTo(box.max.y, 6);
  });

  it('a path box comes from its shape; text has none without a layout', () => {
    expect(shapeBox(square(0, 20))).toEqual({ min: { x: 0, y: 0 }, max: { x: 20, y: 20 } });
    expect(shapeBox(text('A'))).toBeNull();
  });
});

// ----- letters and adjustments -----------------------------------------------------------------------

describe('letters and per-letter adjustments (LT-10)', () => {
  it('counts characters without line breaks', () => {
    const ls = letters('Ab\nçd');
    expect(ls.map((l) => [l.index, l.ch, l.line, l.col])).toEqual([
      [0, 'A', 0, 0],
      [1, 'b', 0, 1],
      [2, 'ç', 1, 0],
      [3, 'd', 1, 1],
    ]);
  });

  it('keeps only real adjustments, sorted', () => {
    const spec = withOverrides({ ...defaultTextSpec(), text: 'ABC' }, [2, 0], (o) => ({ offset: { x: o.index, y: 0 } }));
    expect(spec.glyph_overrides?.map((g) => g.index)).toEqual([2]);
    expect(overrideOf(spec, 2).offset).toEqual({ x: 2, y: 0 });
    expect(isDefaultOverride(overrideOf(spec, 1))).toBe(true);
    expect(normalizeOverrides([{ index: 1, offset: { x: 0, y: 0 }, rotation_deg: 0, scale: 1, thread: null }])).toBeUndefined();
    expect(resetOverrides(spec, null).glyph_overrides).toBeUndefined();
    expect(resetOverrides(spec, [1]).glyph_overrides?.length).toBe(1);
  });

  it('remaps adjustments when the text is edited', () => {
    const g = (index: number) => ({ index, offset: { x: 1, y: 0 }, rotation_deg: 0, scale: 1, thread: null });
    // "Anna" → "Hanna": the inserted H moves the adjusted letters along
    expect(remapOverrides('Anna', 'Hanna', [g(0), g(3)])?.map((x) => x.index)).toEqual([4]);
    expect(remapOverrides('Anna', 'Annabel', [g(0), g(3)])?.map((x) => x.index)).toEqual([0, 3]);
    expect(remapOverrides('Ece', 'Ezgi', [g(1)])).toBeUndefined();
    expect(remapOverrides('A\nB', 'A\nBC', [g(1)])?.map((x) => x.index)).toEqual([1]);
  });

  it('colour of a letter: its own, else the alternating threads (spaces skipped), else the object', () => {
    const spec = { ...defaultTextSpec(), text: 'A B C', alternate_threads: [3, 5], glyph_overrides: [{ index: 4, offset: { x: 0, y: 0 }, rotation_deg: 0, scale: 1, thread: 7 }] };
    expect([0, 2, 4].map((i) => letterThread(spec, i, 1))).toEqual([3, 5, 7]);
    expect(letterThread({ ...defaultTextSpec(), text: 'AB' }, 1, 2)).toBe(2);
  });

  it('letter order: centre out per line', () => {
    expect(letterSewingOrder({ text: 'ABCDE', letter_order: 'centre_out' })).toEqual([2, 3, 1, 4, 0]);
    expect(letterSewingOrder({ text: 'AB CD', letter_order: 'left_to_right' })).toEqual([0, 1, 3, 4]);
  });
});

// ----- measured layout -----------------------------------------------------------------------------

/** Outlines of the mock layout of `spec` (shape coordinates). */
const mockOutlines = (spec: TextSpec) => mockTextGlyphs(spec).flatMap((g) => g.strokes.map((points) => ({ points, closed: false })));

describe('measured letter layout', () => {
  for (const align of ['left', 'center', 'right'] as const) {
    it(`two probes extrapolate exactly to the object's spacing (${align})`, () => {
      const spec: TextSpec = { ...defaultTextSpec(), text: 'AB C\nDEF', align, letter_spacing: 1.3, line_spacing: 1.4, height_mm: 8 };
      const sp = probeSpacings(spec.height_mm);
      const a = readProbe(spec, sp.a.lsp, mockOutlines(probeSpec(spec, sp.a.ls, sp.a.lsp)))!;
      const b = readProbe(spec, sp.b.lsp, mockOutlines(probeSpec(spec, sp.b.ls, sp.b.lsp)))!;
      expect(a.size).toBe(6);
      const got = combineProbes(spec, { ...sp.a, boxes: a }, { ...sp.b, boxes: b });
      const want = mockTextGlyphs(spec);
      expect(got.map((g) => g.index)).toEqual(want.map((g) => g.geom.index));
      got.forEach((g, i) => {
        expect(g.box.min.x).toBeCloseTo(want[i].geom.box.min.x, 6);
        expect(g.box.min.y).toBeCloseTo(want[i].geom.box.min.y, 6);
        expect(g.line).toBe(want[i].geom.line);
      });
    });
  }

  it('a probe that does not match the text fails cleanly', () => {
    const spec: TextSpec = { ...defaultTextSpec(), text: 'ABC' };
    expect(readProbe(spec, 6, mockOutlines(probeSpec({ ...spec, text: 'AB' }, 50, 6)))).toBeNull();
  });

  it('clusters polylines by distance', () => {
    const l = (x: number) => ({ closed: false, points: [{ x, y: 0 }, { x: x + 1, y: 0 }] });
    expect(clusterPolylines([l(0), l(1.5), l(10)], 1).length).toBe(2);
  });

  it('places letters on an arc like kasnak-text (middle letter on top, unrotated)', () => {
    const spec = { baseline: { type: 'arc' as const, radius: 30, clockwise: true }, align: 'center' as const };
    const mid = placeOnBaseline(spec, 0, 0, 4);
    expect(mid.pos.x).toBeCloseTo(0, 9);
    expect(mid.pos.y).toBeCloseTo(0, 9);
    expect(mid.angle).toBeCloseTo(0, 9);
    const right = placeOnBaseline(spec, 10, 0, 4);
    expect(Math.hypot(right.pos.x, right.pos.y - 30)).toBeCloseTo(30, 9);
    expect(right.angle).toBeGreaterThan(0);
    const circle = placeOnBaseline({ baseline: { type: 'circle', radius: 20 }, align: 'center' }, 0, 0, 4);
    expect(circle.pos).toEqual({ x: 0, y: -20 });
  });

  it('estimates letters from outlines when probes are not possible', () => {
    const o = text('AB C', {}, 5, 5);
    const outlines = mockOutlines(o.shape as TextSpec).map((l) => ({ ...l, points: l.points.map((p) => ({ x: p.x + 5, y: p.y + 5 })) }));
    const est = estimateLayout(o, outlines)!;
    expect(est.exact).toBe(false);
    expect(est.letters.map((g) => g.ch)).toEqual(['A', 'B', 'C']);
    expect(estimateLayout(text('A', { baseline: { type: 'arc', radius: 30, clockwise: true } }), outlines)).toBeNull();
  });

  it('estimates right-to-left letters from the right (D-117)', () => {
    // Three ink boxes left to right; the text reads from the right, so its first letter is the rightmost.
    const o = text('שלו', {}, 0, 0);
    const ink = [0, 10, 20].map((x) => ({ closed: true, points: [{ x, y: -4 }, { x: x + 5, y: -4 }, { x: x + 5, y: 0 }, { x, y: 0 }] }));
    const est = estimateLayout(o, ink)!;
    const first = est.letters.find((g) => g.ch === 'ש')!;
    const last = est.letters.find((g) => g.ch === 'ו')!;
    expect(first.box.min.x).toBeGreaterThan(last.box.min.x);
  });

  it('measures a text object in the scratch document, cached', async () => {
    const t = text('HELLO', { letter_spacing: 0.5 }, 10, 20);
    const { c, engine, done } = await setup([t]);
    const l1 = await measureLayout(c, t);
    expect(l1?.exact).toBe(true);
    expect(l1!.letters.map((g) => g.ch).join('')).toBe('HELLO');
    const want = mockTextGlyphs(t.shape as TextSpec);
    l1!.letters.forEach((g, i) => expect(g.box.min.x).toBeCloseTo(want[i].geom.box.min.x, 6));
    const docs = engine.mock.documents().length;
    expect(await measureLayout(c, t)).toBe(l1); // cached: no new probe
    expect(engine.mock.documents().length).toBe(docs);
    await done();
  });

  it('letter handles sit on the letters: straight, arc, moved, envelope', async () => {
    const t = text('ABC', { height_mm: 10, baseline: { type: 'arc', radius: 40, clockwise: true }, glyph_overrides: [{ index: 1, offset: { x: 0, y: -3 }, rotation_deg: 20, scale: 1.2, thread: null }] }, 3, 4);
    t.envelope = presetEnvelope('arch_up');
    const { c, engine, done } = await setup([t]);
    const layout = (await measureLayout(c, t))!;
    const handles = lettersOnCanvas(t, layout.letters);
    // the mock draws each letter with the same model: the handle is the centre of the letter's
    // outline box before rotation; compare with the drawn strokes' centre loosely
    const outlines = await engine.objectOutlines(t.id);
    const all = boundsOfPoints(outlines.flatMap((l) => l.points))!;
    for (const h of handles) {
      expect(h.centre.x).toBeGreaterThan(all.min.x - 1);
      expect(h.centre.x).toBeLessThan(all.max.x + 1);
      expect(h.centre.y).toBeGreaterThan(all.min.y - 1);
      expect(h.centre.y).toBeLessThan(all.max.y + 1);
    }
    expect(handles[0].centre.x).toBeLessThan(handles[1].centre.x);
    expect(handles[1].centre.x).toBeLessThan(handles[2].centre.x);
    expect(textShapeBox(t.shape as TextSpec, layout.letters)).not.toBeNull();
    await done();
  });

  it('probeLayout copes with characters the font lacks', async () => {
    const { c, done } = await setup([]);
    const l = await probeLayout(c, { ...defaultTextSpec(), text: 'A€B' }, { name: 'x', min_height_mm: 5, max_height_mm: 50, chars: ['A', 'B'], kind: 'stroke', license: null });
    expect(l?.letters.map((g) => g.ch)).toEqual(['A', 'B']);
    expect(previewText('\n  Ayşe Yılmaz\nB', 'Abc')).toBe('Ayşe Yılmaz');
    expect(previewText('', 'Abc')).toBe('Abc');
    await done();
  });
});

// ----- the letters tool -------------------------------------------------------------------------------

describe('letters tool (LT-10)', () => {
  async function lettersTool(spec: Partial<TextSpec> = {}) {
    const t = text('ABC', { height_mm: 10, ...spec });
    const s = await setup([t]);
    s.c.select([t.id]);
    await s.c.settled();
    s.c.setTool('letters');
    const tool = createTool('letters', s.ctx);
    tool.activate?.();
    await until(() => s.store.getState().toolPreview?.kind === 'marks' && (s.store.getState().toolPreview as { dots?: unknown[] }).dots!.length >= 3);
    const handles = () => {
      const o = s.obj(t.id);
      return lettersOnCanvasNow(o);
    };
    const layout = (await measureLayout(s.c, t))!;
    const lettersOnCanvasNow = (o: KObject) => lettersOnCanvas(o, layout.letters);
    return { ...s, t, tool, handles };
  }

  it('drag a letter: live preview, one undo step "Move letter", the text stays text', async () => {
    const { tool, at, handles, obj, t, c, label, engine, done } = await lettersTool();
    const h = handles()[1].centre;
    const before = engine.mock.calls.filter((x) => x === 'previewPattern').length;
    tool.down!(at(h.x, h.y));
    for (let k = 1; k <= 4; k++) tool.move!(at(h.x + k, h.y - k / 2));
    expect(engine.mock.calls.filter((x) => x === 'previewPattern').length).toBeGreaterThan(before);
    tool.up!(at(h.x + 4, h.y - 2, { buttons: 0 }));
    await c.settled();
    const s = obj(t.id).shape as TextSpec;
    expect(obj(t.id).shape.type).toBe('text');
    expect(s.glyph_overrides).toEqual([{ index: 1, offset: { x: 4, y: -2 }, rotation_deg: 0, scale: 1, thread: null }]);
    expect(label()).toBe('Move letter');
    await c.undo();
    expect((obj(t.id).shape as TextSpec).glyph_overrides).toBeUndefined();
    tool.dispose?.();
    await done();
  });

  it('click selects; the knob turns, Shift+drag sizes, Delete resets, Tab steps', async () => {
    const { tool, at, handles, obj, t, c, store, ctx, label, done } = await lettersTool();
    const h0 = handles()[0];
    tool.down!(at(h0.centre.x, h0.centre.y));
    tool.up!(at(h0.centre.x, h0.centre.y, { buttons: 0 }));
    expect(store.getState().lettering.letterSel).toEqual({ id: t.id, indices: [0] });
    // rotate knob above the letter
    const marks = store.getState().toolPreview as { dots: { p: { x: number; y: number }; cls: string }[] };
    const knob = marks.dots.find((d) => d.cls.startsWith('k-letter-rotate'))!.p;
    tool.down!(at(knob.x, knob.y));
    const c0 = h0.centre;
    // move the pointer a quarter turn around the letter centre (clockwise on screen)
    const r = Math.hypot(knob.x - c0.x, knob.y - c0.y);
    tool.move!(at(c0.x + r * 0.7, c0.y - r * 0.7));
    tool.move!(at(c0.x + r, c0.y));
    tool.up!(at(c0.x + r, c0.y, { buttons: 0 }));
    await c.settled();
    expect(overrideOf(obj(t.id).shape as TextSpec, 0).rotation_deg).toBe(90);
    expect(label()).toBe('Turn letter');
    // Shift+drag away from the baseline centre: bigger
    const h = handles()[0];
    const d = { x: h.centre.x - h.base.x, y: h.centre.y - h.base.y };
    tool.down!(at(h.centre.x, h.centre.y, { shift: true }));
    tool.move!(at(h.base.x + d.x * 1.5, h.base.y + d.y * 1.5, { shift: true }));
    tool.move!(at(h.base.x + d.x * 2, h.base.y + d.y * 2, { shift: true }));
    tool.up!(at(h.base.x + d.x * 2, h.base.y + d.y * 2, { shift: true, buttons: 0 }));
    await c.settled();
    expect(overrideOf(obj(t.id).shape as TextSpec, 0).scale).toBeCloseTo(2, 1);
    expect(label()).toBe('Resize letter');
    // Delete resets the selected letter
    expect(tool.key!(new KeyboardEvent('keydown', { key: 'Delete' }))).toBe(true);
    await c.settled();
    expect((obj(t.id).shape as TextSpec).glyph_overrides).toBeUndefined();
    // Tab steps to the next letter
    tool.key!(new KeyboardEvent('keydown', { key: 'Tab' }));
    expect(store.getState().lettering.letterSel?.indices).toEqual([1]);
    expect(tool.hint()).toBe('lettering.hints.lettersSelected');
    void ctx;
    tool.dispose?.();
    await done();
  });

  it('arrow keys nudge the selected letters as one step; Esc leaves', async () => {
    const { tool, store, obj, t, c, label, done } = await lettersTool();
    store.setState({ lettering: { ...store.getState().lettering, letterSel: { id: t.id, indices: [0, 2] } } });
    for (let k = 0; k < 3; k++) tool.key!(new KeyboardEvent('keydown', { key: 'ArrowRight', shiftKey: true }));
    await new Promise((r) => setTimeout(r, 520));
    await c.settled();
    const s = obj(t.id).shape as TextSpec;
    expect(s.glyph_overrides?.map((g) => [g.index, g.offset.x])).toEqual([
      [0, 3],
      [2, 3],
    ]);
    expect(label()).toBe('Move letter');
    tool.key!(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(store.getState().lettering.letterSel).toBeNull();
    tool.key!(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(store.getState().tool).toBe('select');
    tool.dispose?.();
    await done();
  });

  it('drags the shadow', async () => {
    const { tool, store, at, obj, t, c, label, done } = await lettersTool({ shadow: { offset: { x: 1, y: 1 }, stitch: 'fill', thread: null } });
    const marks = store.getState().toolPreview as { dots: { p: { x: number; y: number }; cls: string }[] };
    const sh = marks.dots.find((d) => d.cls.startsWith('k-shadow-handle'))!.p;
    tool.down!(at(sh.x, sh.y));
    tool.move!(at(sh.x + 2, sh.y));
    tool.move!(at(sh.x + 4, sh.y));
    tool.up!(at(sh.x + 4, sh.y, { buttons: 0 }));
    await c.settled();
    expect((obj(t.id).shape as TextSpec).shadow?.offset).toEqual({ x: 2, y: 1 });
    expect(label()).toBe('Move shadow');
    tool.dispose?.();
    await done();
  });
});

// ----- the envelope tool ---------------------------------------------------------------------------------

describe('envelope tool and commands (LT-11, AR-21)', () => {
  it('a preset, a dragged point (one step, custom) and removing it — on a shape and on text', async () => {
    const sq = square(0, 20);
    const t = text('ARCH', { height_mm: 10 }, 0, 40);
    const { c, ctx, at, obj, label, store, engine, done } = await setup([sq, t]);
    await setEnvelope(c, [sq.id], presetEnvelope('arch_up'));
    expect(obj(sq.id).envelope?.preset).toBe('arch_up');
    expect(label()).toBe('Envelope');
    // the outline is warped: the middle of the top edge is higher than its ends
    const lines = await engine.objectOutlines(sq.id);
    expect(Math.min(...lines[0].points.map((p) => p.y))).toBeLessThan(0.01);
    c.select([sq.id]);
    c.setTool('envelope');
    const tool = createTool('envelope', ctx);
    tool.activate?.();
    await until(() => (store.getState().toolPreview as { dots?: unknown[] } | null)?.dots?.length === 8);
    // drag the top-left corner (normalised (0, 0.3) → world (0, 6)) up by 4 mm
    tool.down!(at(0, 6));
    tool.move!(at(0, 4));
    tool.move!(at(0, 2));
    tool.up!(at(0, 2, { buttons: 0 }));
    await c.settled();
    const env = obj(sq.id).envelope!;
    expect(env.preset).toBe('custom');
    expect(env.top[0].y).toBeCloseTo(0.1, 3);
    expect(label()).toBe('Envelope');
    expect(tool.key!(new KeyboardEvent('keydown', { key: 'Delete' }))).toBe(true);
    await c.settled();
    expect(obj(sq.id).envelope).toBeUndefined();
    expect(label()).toBe('Remove envelope');
    tool.dispose?.();
    // text: the box comes from the measured layout
    c.select([t.id]);
    const tool2 = createTool('envelope', ctx);
    tool2.activate?.();
    await until(() => (store.getState().toolPreview as { dots?: unknown[] } | null)?.dots?.length === 8);
    tool2.dispose?.();
    await done();
  });
});

// ----- guides, convert, fonts ---------------------------------------------------------------------------

describe('guides (OS-13), convert to objects (LT-18), fonts (LT-02, LT-15, LT-04)', () => {
  it('guides are never stitched and toggle back', async () => {
    const a = square(0);
    const b = square(40);
    const { c, store, obj, label, done } = await setup([a, b]);
    const full = store.getState().stats!.stitch_count;
    c.select([a.id]);
    await toggleGuide(c);
    await c.settled();
    expect(obj(a.id).guide).toBe(true);
    expect(label()).toBe('Make guide');
    expect(store.getState().stats!.stitch_count).toBeLessThan(full);
    const actions = createActions(c);
    expect(actions.find((x) => x.id === 'edit.toggleGuide')!.dynamicLabel!(store.getState())).toBe('Make stitched again');
    await toggleGuide(c);
    await c.settled();
    expect(obj(a.id).guide).toBeUndefined();
    expect(store.getState().stats!.stitch_count).toBe(full);
    await done();
  });

  it('converts text into its letters (one engine change), selects them; break apart does the same', async () => {
    const t = text('AB', {}, 0, 0);
    const { c, store, label, done } = await setup([t, square(30)]);
    c.select([t.id]);
    expect(canConvertText(c, store.getState())).toBe(true);
    await convertTextToObjects(c);
    const d = store.getState().design!;
    expect(d.objects.map((o) => o.name)).toEqual(['A', 'B', 'Square 30']);
    expect(store.getState().selection.length).toBe(2);
    expect(label()).toBe('Convert text to objects');
    await c.undo();
    expect(store.getState().design!.objects[0].shape.type).toBe('text');
    // break apart (AR-14) takes text too
    c.select([t.id]);
    const brk = createActions(c).find((a) => a.id === 'shape.breakApart')!;
    expect(brk.enabled!(store.getState())).toBe(true);
    brk.run();
    await until(() => store.getState().design!.objects.length === 3);
    await done();
  });

  it('font keys, groups, facts and size ranges', async () => {
    expect(fontKey(fontFromKey('s:Georgia'))).toBe('s:Georgia');
    expect(fontFromKey('e:abc.kasfont')).toEqual({ source: 'embedded', asset: 'abc.kasfont' });
    expect(fontCategory('kasnak-script')).toBe('script');
    expect(fontCategory('Georgia')).toBe('serif');
    expect(fontCategory('Noto Sans')).toBe('sans');
    expect(fontCategory('kasnak-block')).toBe('block');
    expect(fontCategory('kasnak-small')).toBe('small');
    expect(fontCategory('Anything', { name: 'x', min_height_mm: 3, max_height_mm: 9, chars: [], kind: 'stroke', license: null })).toBe('small');
    expect(charGroup('a')).toBe('letters');
    expect(charGroup('ş')).toBe('accented');
    expect(charGroup('7')).toBe('digits');
    expect(charGroup('!')).toBe('punctuation');
    expect(charGroup('♥')).toBe('symbols');
    const { c, done } = await setup([]);
    const info = await loadFontInfo(c.engine, { source: 'builtin', name: 'kasnak-script' });
    expect(info).toMatchObject({ min_height_mm: 8, max_height_mm: 80 });
    expect(sizeStatus(6, info)).toBe('small');
    expect(sizeStatus(20, info)).toBe('ok');
    expect(sizeStatus(90, info)).toBe('large');
    expect(sizeStatus(5, null)).toBeNull();
    await done();
  });

  it('new text below the default font’s range starts in Kasnak Small, once; other text never switches', async () => {
    const t = text('Ada');
    const { c, obj, done } = await setup([t]);
    const sans = { name: 'kasnak-sans', min_height_mm: 6.5, max_height_mm: 53, chars: [], kind: 'stroke', license: null } as unknown as FontInfo;
    const small = { ...sans, name: 'kasnak-small', min_height_mm: 4, max_height_mm: 14 } as FontInfo;
    const o = obj(t.id);
    expect(smallFontForNewText(c, o, 5, sans, small)).toBeNull(); // not added in this session
    markNewText(c, o.id);
    expect(smallFontForNewText(c, o, 8, sans, small)).toBeNull(); // in range
    expect(smallFontForNewText(c, o, 3, sans, small)).toBeNull(); // below Kasnak Small too
    expect(smallFontForNewText(c, o, 5, sans, small)).toEqual({ source: 'builtin', name: 'kasnak-small' });
    expect(smallFontForNewText(c, o, 5, sans, small)).toBeNull(); // only once
    await done();
  });

  it('favourites and my fonts persist; a my font is embedded when used (one undo step)', async () => {
    const t = text('Ada');
    const { c, store, engine, obj, label, done } = await setup([t]);
    toggleFavourite(c, 'b:kasnak-script');
    expect(engine.mock.settings.get(LETTERING_SETTINGS.favourites)).toEqual(['b:kasnak-script']);
    const conv = await engine.convertFont!('My Hand.ttf', new Uint8Array([0, 1, 0, 0, 9, 9]));
    const font = addMyFont(c, conv.name, conv.kasfont, conv.notes, 'My Hand.ttf')!;
    expect(store.getState().lettering.myFonts[0].name).toBe('My Hand');
    expect(sanitizeMyFonts(engine.mock.settings.get(LETTERING_SETTINGS.myFonts))[0].id).toBe(font.id);
    await applyFont(c, [t.id], `m:${font.id}`);
    const f = (obj(t.id).shape as TextSpec).font;
    expect(f.source).toBe('embedded');
    expect(label()).toBe('Change font');
    expect(await loadFontInfo(c.engine, f)).toMatchObject({ name: 'My Hand', min_height_mm: 6 });
    // reload from settings
    store.setState({ lettering: { ...store.getState().lettering, myFonts: [], favourites: [] } });
    await loadLetteringPrefs(c);
    expect(store.getState().lettering.favourites).toEqual(['b:kasnak-script']);
    expect(store.getState().lettering.myFonts[0].asset).toBe(f.source === 'embedded' ? f.asset : '');
    await done();
  });

  it('convertFont refuses files that are not fonts', async () => {
    const { engine, done } = await setup([]);
    await expect(engine.convertFont!('photo.ttf', new Uint8Array([0xff, 0xd8, 0, 0]))).rejects.toThrow(/not a TrueType/);
    await done();
  });

  it('settings sanitizers and base64', () => {
    expect(sanitizeFavourites(['b:x', 5, 'b:x', 's:Arial'])).toEqual(['b:x', 's:Arial']);
    expect(sanitizeMyFonts([{ id: 'a', name: ' A ', data: 'QUJD' }, { id: 'b' }])).toEqual([{ id: 'a', name: 'A', data: 'QUJD', size: 3, notes: [], source: '', created: '' }]);
    const bytes = new Uint8Array(70000).map((_, i) => i % 251);
    expect(fromBase64(toBase64(bytes))).toEqual(bytes);
  });

  it('scratch outlines: a font the engine cannot load fails only its object', async () => {
    const { c, done } = await setup([]);
    const good = text('A');
    const bad = newObject({ type: 'text', ...defaultTextSpec(), text: 'A', font: { source: 'builtin', name: 'nope' } }, defaultStitch('satin'), 0, 'x');
    const res = await scratchOutlines(c, [good, bad]);
    expect(res[0]?.length).toBeGreaterThan(0);
    // the mock draws unknown built-in fonts with its stroke font, so both work there
    expect(res.length).toBe(2);
    await done();
  });
});

// ----- mock lettering (the stand-in sews effects and colours) ---------------------------------------

describe('mock lettering effects', () => {
  it('per-letter and alternating colours, border and shadow sew in their own colour blocks', async () => {
    const t = text('ABC', { alternate_threads: [1, 2], border: { stitch: 'run', width: 1, offset: 1, thread: 3 }, shadow: { offset: { x: 1, y: 1 }, stitch: 'run', thread: 4 } });
    const { store, done } = await setup([t]);
    const p = store.getState().pattern!;
    const names = p.threads.map((th) => th.name);
    expect(names.length).toBe(1 + 3 + 1); // shadow, A / B / C alternating, border
    expect(names[0]).toBe(store.getState().design!.palette[4].name);
    expect(names[names.length - 1]).toBe(store.getState().design!.palette[3].name);
    expect(decodeBuffer(p.buffer).count).toBeGreaterThan(10);
    await done();
  });

  it('outlines-only tracing makes guide objects (AD-06)', async () => {
    const { c, store, done } = await setup([]);
    await c.autoDigitize(new Uint8Array([1, 2, 3]), { width_mm: 40, outlines_only: true }, 'pic.png');
    await c.settled();
    const objs = store.getState().design!.objects;
    expect(objs.length).toBe(2);
    expect(objs.every((o) => o.guide)).toBe(true);
    expect(store.getState().stats!.stitch_count).toBe(0);
    await done();
  });
});

// ----- name lists (LT-22) --------------------------------------------------------------------------

describe('name lists (LT-22)', () => {
  it('reads pasted / imported tables', () => {
    expect(parseTable('Name\tNumber\r\nEce\t7\nAli\t10\n')).toEqual([
      ['Name', 'Number'],
      ['Ece', '7'],
      ['Ali', '10'],
    ]);
    expect(parseTable('\uFEFFad;no\n"Yılmaz; A.";"1"\n')).toEqual([
      ['ad', 'no'],
      ['Yılmaz; A.', '1'],
    ]);
    expect(parseTable('a,"b ""c""",d')).toEqual([['a', 'b "c"', 'd']]);
    expect(parseTable('Ece\nAli\n\n')).toEqual([['Ece'], ['Ali']]);
  });

  it('grid edits, header-mapped paste, rows and preview commands', () => {
    const t1 = text('NAME');
    t1.shape = { ...(t1.shape as TextSpec), type: 'text', placeholder: 'Name' };
    const t2 = text('00');
    t2.shape = { ...(t2.shape as TextSpec), type: 'text', placeholder: 'Number' };
    const design = { ...createMockEngine().mock.getDesign(), objects: [t1, t2], roster: { columns: ['Number', 'Club'], rows: [['7', 'X']] } };
    expect(placeholders(design).map((p) => p.column)).toEqual(['Name', 'Number']);
    expect(rosterColumns(design)).toEqual(['Number', 'Club', 'Name']);
    let r = normalizedRoster(design);
    expect(r.rows).toEqual([['7', 'X', '']]);
    r = setCell(r, 0, 2, 'Ece');
    r = pasteTable(r, parseTable('Name\tNumber\nAli\t10\nZeynep\t3'), 1, 0).roster;
    expect(r.rows).toEqual([
      ['7', 'X', 'Ece'],
      ['10', '', 'Ali'],
      ['3', '', 'Zeynep'],
    ]);
    r = pasteTable(r, [['99', 'Y']], 3, 0).roster;
    expect(r.rows[3]).toEqual(['99', 'Y', '']);
    expect(removeRows(addRow(r, 1), [1]).rows).toEqual(r.rows);
    expect(moveRow(r, 0, 2).rows[2]).toEqual(['7', 'X', 'Ece']);
    expect(cellText(r, 3, 'Name', 'NAME')).toBe('NAME');
    const cmd = rowPreviewCommand({ ...design, roster: r }, r, 1)!;
    expect(cmd.type === 'batch' && cmd.commands.map((x) => (x.type === 'update_object' && x.object.shape.type === 'text' ? x.object.shape.text : ''))).toEqual(['Ali', '10']);
    expect(storedRoster({ columns: ['A'], rows: [['x'], ['']] })).toEqual({ columns: ['A'], rows: [['x']] });
  });

  it('marks a field, stores the list (one step each) and exports per row, combined, to a folder', async () => {
    const t = text('NAME', {}, 0, 0);
    const { c, engine, obj, label, store, done } = await setup([t]);
    await setPlaceholder(c, t.id, 'Name');
    expect((obj(t.id).shape as TextSpec).placeholder).toBe('Name');
    expect(label()).toBe('Name field');
    await saveRoster(c, { columns: ['Name'], rows: [['Ece'], ['Ali'], ['Zeynep']] });
    expect(store.getState().design!.roster?.rows.length).toBe(3);
    expect(label()).toBe('Edit name list');
    // desktop without folder picking: one ZIP download
    expect(await exportRoster(c, 'dst', false)).toBe(true);
    const zip = engine.mock.saved.at(-1)!;
    expect(zip.name).toMatch(/\.zip$/);
    expect(new DataView(zip.data.buffer, zip.data.byteOffset).getUint32(0, true)).toBe(0x04034b50);
    expect(engine.mock.rosterExports.at(-1)).toEqual({ format: 'dst', options: { combined: false } });
    // combined: one machine file
    expect(await exportRoster(c, 'pes', true)).toBe(true);
    expect(engine.mock.saved.at(-1)!.name).toMatch(/names\.pes$/);
    expect(engine.mock.settings.get(LETTERING_SETTINGS.rosterExport)).toEqual({ format: 'pes', combined: true });
    await done();
    // with a folder: one file per row written there
    const s2 = await setup([{ ...t, shape: { ...(t.shape as TextSpec), type: 'text', placeholder: 'Name' } }], { pickFolder: 'C:\\out' }, { roster: { columns: ['Name'], rows: [['Ece'], ['Ece']] } });
    expect(await exportRoster(s2.c, 'dst', false)).toBe(true);
    expect(s2.engine.mock.written.map((w) => w.path)).toEqual(['C:\\out\\Untitled - Ece.dst', 'C:\\out\\Untitled - Ece (2).dst']);
    await s2.done();
  });

  it('zip files: CRC-32 and unique names', () => {
    expect(crc32(new TextEncoder().encode('123456789'))).toBe(0xcbf43926);
    expect(uniqueNames(['a.dst', 'A.dst', 'b/c.dst'])).toEqual(['a.dst', 'A (2).dst', 'b_c.dst']);
    const z = createZip([{ name: 'ş.txt', bytes: new TextEncoder().encode('hi') }]);
    const v = new DataView(z.buffer);
    expect(v.getUint32(z.length - 22, true)).toBe(0x06054b50);
    expect(v.getUint16(z.length - 22 + 10, true)).toBe(1);
  });
});

// ----- registry --------------------------------------------------------------------------------------------

describe('lettering actions', () => {
  it('are registered with their shortcuts and follow the selection', async () => {
    const t = text('Hi');
    const { c, store, done } = await setup([t, square(30)]);
    const actions = createActions(c);
    const ids = ['edit.adjustLetters', 'edit.resetLetters', 'edit.envelope', 'edit.chooseFont', 'edit.insertSymbol', 'file.makeFont', 'edit.textToObjects', 'edit.toggleGuide', 'file.roster'];
    for (const id of ids) expect(actions.some((a) => a.id === id), id).toBe(true);
    const get = (id: string) => actions.find((a) => a.id === id)!;
    expect(get('edit.adjustLetters').keys).toEqual(['shift+l']);
    expect(get('edit.adjustLetters').enabled!(store.getState())).toBe(false);
    c.select([t.id]);
    expect(get('edit.adjustLetters').enabled!(store.getState())).toBe(true);
    get('edit.adjustLetters').run();
    expect(store.getState().tool).toBe('letters');
    get('edit.chooseFont').run();
    expect(store.getState().focusField).toBe('lettering:font');
    get('file.roster').run();
    expect(isFunctionPanelOpen(c, ROSTER_FN)).toBe(true);
    expect(store.getState().dialog).toBeNull();
    // one function at a time: the font wizard replaces the name list
    get('file.makeFont').run();
    expect(isFunctionPanelOpen(c, FONT_WIZARD_FN)).toBe(true);
    closeFunctionPanel(c);
    expect(get('edit.resetLetters').enabled!(store.getState())).toBe(false);
    await resetLetters(c, t.id, null);
    await done();
  });

  // ui-fn (hooping/roster/font)
  it('the font wizard is hidden when the engine cannot convert fonts (web edition)', async () => {
    const { c, done } = await setup([text('Hi')], { convertFont: false });
    // not in the menus or the palette
    expect(createActions(c).some((a) => a.id === 'file.makeFont' && a.available !== false)).toBe(false);
    openFontWizard(c);
    expect(isFunctionPanelOpen(c)).toBe(false);
    await done();
  });
});
