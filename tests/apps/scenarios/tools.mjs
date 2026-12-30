// Every tool of the canvas, used with a finger from picking it to the finished result. Places are millimetres of the
// design (the 100 × 100 hoop, its middle is 0, 0): x −40…40 and y −35…25 are free of the floating bars on every screen.
import { equal, ok, sleep, until } from '../page.mjs';
import { drawPicture } from '../pictures.mjs';
import { command, design, emptySpot, intoEditor, stitches, undoable } from '../steps.mjs';

// ---------------------------------------------------------------- picking a tool

const GROUPS = {
  select: ['select', 'nodes', 'knife', 'shapeBuilder', 'hand', 'measure', 'eyedropper', 'comment'],
  shapes: ['rect', 'ellipse', 'ring', 'polygon', 'star'],
  lines: ['line', 'pen', 'freehand', 'fillBrush', 'smoothBrush', 'pathEraser', 'joinBrush', 'satin', 'column', 'openShape'],
  fills: ['closedShape', 'hole', 'angleLines', 'region'],
  lettering: ['text'],
  special: ['manual', 'applique'],
};
/** From the bar: the group, then the tool. */
async function pick(app, tool) {
  const group = Object.keys(GROUPS).find((g) => GROUPS[g].includes(tool));
  await app.press(/./, `.k-gtab[data-group="${group}"]`);
  await app.press(/./, `.k-gtab-pop [data-tool="${tool}"]`);
  await until(`the tool ${tool}`, () => app.ev(`!document.querySelector('.k-gtab-pop') && !!document.querySelector('.k-gtab.active[data-group="${group}"]')`));
}
const option = (app, re) => app.press(re, '.k-tool-options button');
const offers = (app, re) => app.has(re, '.k-tool-options button');

/** Type into a number field of the tool. */
async function number(app, label, n) {
  const field = `.k-tool-options input[aria-label="${label}"]:not([type=range])`;
  await app.press(/./, field);
  await app.key('a', { ctrl: true });
  await app.type(String(n));
  await app.key('Enter');
  await until(`${label} ${n}`, () => app.ev(`parseFloat(document.querySelector('${field}').value) === ${n}`));
  if (!(await app.typing())) return;
  await app.tap(...(await emptySpot(app, '.k-canvas'))); // the first touch only puts the keyboard away
  await until('the end of typing', async () => !(await app.typing()));
}

// ---------------------------------------------------------------- the finger, in millimetres

/** Nothing may lie over the canvas where the finger goes down. */
async function free(app, [x, y], what) {
  const over = await app.ev(`(() => { const hit = document.elementFromPoint(${x}, ${y}); return hit?.matches('.k-canvas, .k-canvas > canvas, .k-canvas > svg, .k-canvas > svg *') ? '' : hit?.closest('[class]')?.getAttribute('class') || 'the edge'; })()`);
  if (over) throw new Error(`${what} is not free for a finger: ${over} at ${Math.round(x)}, ${Math.round(y)}`);
  return [x, y];
}
/** Where a place of the design is on the screen. */
const at = async (app, [x, y]) => free(app, await app.ev(`(() => { const m = document.querySelector('.k-canvas-overlay > g[transform]').getScreenCTM(); return [m.a * ${x} + m.e, m.d * ${y} + m.f]; })()`), `${x}, ${y} mm`);
const tapAt = async (app, ...places) => { for (const p of places) await app.tap(...(await at(app, p))); };
const dragAt = async (app, from, to, o) => app.drag(...(await at(app, from)), ...(await at(app, to)), o);
/** A finger that stays: the menu of that place. */
async function menuAt(app, place, item) {
  const [x, y] = await at(app, place);
  if (app.kind === 'ios') await app.hold(x, y, 0.9);
  else {
    await app.touch('touchStart', [{ x, y }]);
    await sleep(900);
    // a device sends no click after a long press; the browser on a computer does, unless the touch is taken away
    await app.touch(app.kind === 'browser' ? 'touchCancel' : 'touchEnd', []);
    await sleep(300);
  }
  await app.press(item, '.k-menu [role=menuitem]');
}
/** The middle of something drawn on the canvas (a handle), `nth` of its kind. */
const mark = (app, sel, nth = 0) => until(`${sel} ${nth}`, () => app.ev(`(() => { const r = document.querySelectorAll('.k-canvas-overlay ${sel}')[${nth}]?.getBoundingClientRect(); return r && [r.x + r.width / 2, r.y + r.height / 2]; })()`));
/** Pull a handle by millimetres; `miss` = pixels the finger lands beside it. */
async function pull(app, sel, nth, [dx, dy], miss = 0) {
  const [x, y] = await free(app, await mark(app, sel, nth), sel);
  const mm = await zoom(app);
  await app.drag(x + miss, y, x + miss + dx * mm, y + dy * mm);
}
const marks = (app, sel) => app.ev(`document.querySelectorAll('.k-canvas-overlay ${sel}').length`);
/** Screen pixels of one millimetre. */
const zoom = (app) => app.ev(`document.querySelector('.k-canvas-overlay > g[transform]').getScreenCTM().a`);

// ---------------------------------------------------------------- the result

const world = (o, p) => { const [a, b, c, d, e, f] = o.transform ?? [1, 0, 0, 1, 0, 0]; return [a * p.x + c * p.y + e, b * p.x + d * p.y + f]; };
/** The points of a shape in the design, per outline. */
const outlines = (o) => (o.shape.path?.subpaths ?? [...o.shape.rail_a.subpaths, ...o.shape.rail_b.subpaths]).map((s) => s.nodes.map((n) => world(o, n.p)));
/** Left, top, right and bottom of points. */
const box = (points) => [Math.min, Math.max].flatMap((f) => [0, 1].map((i) => f(...points.map((p) => p[i]))));
const near = (value, expected, what, tolerance = 2.5) =>
  ok(value.length === expected.length && value.flat().every((v, i) => Math.abs(v - expected.flat()[i]) <= tolerance), `${what}: ${JSON.stringify(value.map((v) => (Array.isArray(v) ? v.map(Math.round) : Math.round(v * 10) / 10)))} instead of ${JSON.stringify(expected)}`);

/** One step of the user: the design changes, Undo takes it back and Redo brings it again. */
async function change(app, what, act) {
  const before = await design(app);
  await act();
  const same = JSON.stringify(before.objects);
  const after = await until(what, async () => { const d = await design(app); return JSON.stringify(d.objects) !== same && d; }, 8000);
  await undoable(app, before);
  await sleep(300); // the bars come back
  return after.objects;
}
/** The same for a tool that makes one new object. */
async function add(app, what, act) {
  const n = (await design(app)).objects.length;
  const objects = await change(app, what, act);
  equal(objects.length, n + 1, `objects after ${what}`);
  return objects.at(-1);
}
const undo = async (app, objects) => {
  await app.press(/^Undo/);
  await until('the step back', async () => (await design(app)).objects.length === objects);
};
/** Undo until the hoop is empty. */
async function empty(app) {
  for (let objects; (objects = (await design(app)).objects).length; ) {
    await app.press(/^Undo/);
    await until('the step back', async () => JSON.stringify((await design(app)).objects) !== JSON.stringify(objects), 2000).catch(() => {}); // a step may change nothing
  }
}
/** A tap beside the hoop's shapes, as far from the handles as there is room, takes the selection away. */
async function beside(app) {
  const spots = [];
  for (const place of [[-46, -36], [46, -36], [-46, 22], [46, 22], [0, 24]]) {
    const [x, y] = await at(app, place).catch(() => []);
    if (x) spots.push([x, y, await app.ev(`Math.min(1e4, ...[...document.querySelectorAll('.k-scale-handle, .k-rotate-handle')].map((e) => { const r = e.getBoundingClientRect(); return Math.hypot(r.x + r.width / 2 - ${x}, r.y + r.height / 2 - ${y}); }))`)]);
  }
  ok(spots.length, 'a free place beside the shapes');
  const [x, y] = spots.sort((p, q) => q[2] - p[2])[0];
  await app.tap(x, y);
  await until('nothing selected', async () => !(await marks(app, '.k-outline-selected')) && !(await marks(app, '.k-bbox')));
}
/** Something for a tool to work on: a filled rectangle, selected. */
async function rectangle(app, from, to) {
  const n = (await design(app)).objects.length;
  await pick(app, 'rect');
  await dragAt(app, from, to);
  await until('the rectangle', async () => (await design(app)).objects.length === n + 1);
  await until('its handles', () => marks(app, '.k-bbox'));
  return (await design(app)).objects.at(-1);
}

/** The text "Kasnak" with its letters in hand. */
async function letters(app) {
  await pick(app, 'text');
  await tapAt(app, [0, -5]);
  await until('the text box with the focus', () => app.typing());
  await app.settle();
  await app.press(/^Done$/);
  // on an upright phone the sheet of the text lies over the options of the tools
  const sheet = '.k-sheetbar button[aria-expanded=true]';
  if (await app.has(/^Properties/, sheet)) await app.press(/^Properties/, sheet);
  ok(await command(app, 'edit.adjustLetters'), 'Adjust letters');
  return (await design(app)).objects[0];
}
/** Two shapes on the canvas in the shape builder. */
async function build(app) {
  await pick(app, 'select');
  await beside(app);
  await dragAt(app, [-46, -34], [44, 20]);
  await until('both selected', async () => (await marks(app, '.k-outline-selected')) === 2);
  await pick(app, 'shapeBuilder');
  await sleep(1000); // the areas are worked out
}
/** The finger goes round once. */
async function loop(app, [x, y], r) {
  const places = [];
  for (let i = 0; i <= 40; i++) places.push(await at(app, [x + r * Math.cos((i * Math.PI) / 20), y + r * Math.sin((i * Math.PI) / 20)]));
  await app.touch('touchStart', [{ x: places[0][0], y: places[0][1] }]);
  for (const p of places.slice(1)) { await app.touch('touchMove', [{ x: p[0], y: p[1] }]); await sleep(20); }
  await app.touch('touchEnd', []);
}
/** A small square of twice `r` mm: dragged from these places it moves, pulled at these corners it grows, and nothing else happens to it. */
async function smallShape(app, r, places, corners) {
  await intoEditor(app);
  const faults = [];
  const check = async (what, act, expected) => {
    const before = await rectangle(app, [-r, -r], [r, r]);
    await act();
    await sleep(700);
    const after = (await design(app)).objects[0];
    try {
      for (const part of ['shape', 'stitch']) ok(JSON.stringify(after[part]) === JSON.stringify(before[part]), `${what}: the ${part} is still the same`);
      near(box(outlines(after)[0]), expected, what);
    } catch (e) { faults.push(e.message.slice(0, 200)); }
    await empty(app);
  };
  // 5 mm up: no edge near a line that would snap it
  for (const [x, y] of places) await check(`dragged from ${x}, ${y}`, () => dragAt(app, [x, y], [x - 20, y - 5]), [-r - 20, -r - 5, r - 20, r - 5]);
  for (const nth of corners) {
    const [dx, dy] = [[-1, -1], 0, [1, -1], 0, [1, 1], 0, [-1, 1]][nth];
    const expected = [dx < 0 ? -r - 6 : -r, dy < 0 ? -r - 6 : -r, dx > 0 ? r + 6 : r, dy > 0 ? r + 6 : r];
    await check(`corner ${nth} pulled`, () => pull(app, '.k-scale-handle', nth, [dx * 6, dy * 6]), expected);
  }
  equal(faults, [], 'faults');
}

export default [
  {
    name: 'Select and move: tap, frame, drag, resize, rotate',
    async run(app) {
      await intoEditor(app);
      const selected = () => marks(app, '.k-outline-selected');
      const a = await rectangle(app, [-38, -12], [-8, 12]);
      const b = await rectangle(app, [8, -12], [38, 12]);
      near(box(outlines(b)[0]), [8, -12, 38, 12], 'the second rectangle');
      equal(await selected(), 1, 'the new shape is selected');

      await beside(app);
      await tapAt(app, [-20, 5]);
      await until('the tapped shape to be selected', async () => (await selected()) === 1);

      let objects = await change(app, 'dragging', () => dragAt(app, [-23, 0], [-27, -18]));
      near(box(outlines(objects[0])[0]), [-42, -30, -12, -6], 'the dragged shape');
      equal([objects[0].id, objects[1]], [a.id, b], 'the same object, and the other one as it was');

      await beside(app);
      await dragAt(app, [-46, -34], [42, 20]);
      await until('both in the frame', async () => (await selected()) === 2);
      await beside(app);
      await dragAt(app, [2, -20], [42, 20]);
      await until('one in the frame', async () => (await selected()) === 1);

      objects = await change(app, 'resizing at the corner', () => pull(app, '.k-scale-handle', 6, [5, -5]));
      near(box(outlines(objects[1])[0]), [13, -12, 38, 8], 'a corner keeps the proportions');
      const miss = 10; // pixels: the handle comes to the finger
      objects = await change(app, 'resizing at the side', () => pull(app, '.k-scale-handle', 3, [-10, 0], miss));
      const right = 28 + miss / (await zoom(app));
      near(box(outlines(objects[1])[0]), [13, -12, right, 8], 'a side changes the width only');

      const middle = [(13 + right) / 2, -2];
      const [cx, cy] = await at(app, middle);
      objects = await change(app, 'rotating', async () => {
        const [x, y] = await mark(app, '.k-rotate-handle');
        await app.drag(x, y, cx + (cy - y), cy); // from above the middle to its right: a quarter turn
      });
      const half = (right - 13) / 2;
      near(box(outlines(objects[1])[0]), [middle[0] - 10, middle[1] - half, middle[0] + 10, middle[1] + half], 'the turned shape');
    },
  },
  {
    name: 'A finger moves and resizes a small shape',
    run: (app) => smallShape(app, 12, [[0, 0]], [0, 2, 6]),
  },
  {
    name: 'A small shape moves from beside its middle, and all its corners resize',
    run: (app) => smallShape(app, 10, [[0, 0], [0, 5], [5, 0], [-4, 4]], [4]),
  },
  {
    name: 'Fingers move and zoom the view and never draw',
    async run(app) {
      await intoEditor(app);
      await pick(app, 'hand');
      const [x, y] = await at(app, [0, 0]);
      const mm = await zoom(app);
      await app.drag(x, y, x + 60, y - 40);
      near([await at(app, [0, 0])], [[x + 60, y - 40]], 'the middle after moving the hand', 3);
      await app.pinch(x, y, 40, 100);
      const bigger = await zoom(app);
      ok(bigger > mm * 1.8, `two fingers apart zoom in (${mm} to ${bigger})`);
      await app.pinch(x, y, 100, 30);
      ok((await zoom(app)) < bigger / 1.8, 'two fingers together zoom out');

      // the same with a drawing tool in hand: nothing is drawn
      await app.press(/^Zoom to fit/, '.k-status-zoom button');
      await pick(app, 'rect');
      await app.pinch(x, y, 40, 90);
      ok((await zoom(app)) > mm * 1.5, 'zoom with a drawing tool');
      await sleep(500);
      equal((await design(app)).objects.length, 0, 'objects after zooming');

      // two fingers between two points of a line add no point
      await app.press(/^Zoom to fit/, '.k-status-zoom button');
      await pick(app, 'line');
      await tapAt(app, [-20, 0], [-10, -20]);
      await app.pinch(x, y, 60, 80);
      await tapAt(app, [10, 0]);
      const line = await add(app, 'the line', () => option(app, /^Done$/));
      near(outlines(line)[0], [[-20, 0], [-10, -20], [10, 0]], 'its points');
    },
  },
  {
    name: 'Rectangle, ellipse, polygon and star, dragged and tapped',
    async run(app) {
      await intoEditor(app);
      for (const [tool, points, prepare] of [['rect', 4], ['ellipse', 4], ['polygon', 8, () => number(app, 'Sides', 8)], ['star', 16, () => number(app, 'Points', 8)]]) {
        await pick(app, tool);
        await prepare?.();
        const drawn = await add(app, `dragging the ${tool}`, async () => { await dragAt(app, [-30, -25], [30, 15]); await until('its handles', () => marks(app, '.k-bbox')); });
        near(box(outlines(drawn)[0]), [-30, -25, 30, 15], `the dragged ${tool}`, 3);
        equal([outlines(drawn)[0].length, drawn.shape.path.subpaths[0].closed, drawn.stitch.type], [points, true, 'fill'], `points, closed and stitch of the ${tool}`);
        ok((await stitches(app)) > 500, 'it is sewn');
        await app.press(/^Undo/);

        await pick(app, tool);
        const tapped = await add(app, `tapping with the ${tool}`, () => tapAt(app, [0, -5]));
        near(box(outlines(tapped)[0]), [-15, -20, 15, 10], `the tapped ${tool}`, 3);
        await app.press(/^Undo/);
        await until('the empty hoop', async () => !(await design(app)).objects.length);
      }
    },
  },
  {
    name: 'Ring: size, width, Done and Cancel',
    async run(app) {
      await intoEditor(app);
      await pick(app, 'ring');
      await dragAt(app, [-25, -30], [25, 20]);
      await until('Cancel', () => offers(app, /^Cancel$/));
      await option(app, /^Cancel$/);
      await sleep(500);
      equal((await design(app)).objects.length, 0, 'objects after Cancel');

      const inner = (o) => box(outlines({ ...o, shape: { ...o.shape, rail_a: { subpaths: [] } } })[0]);
      let o = await add(app, 'the ring with Done', async () => { await dragAt(app, [-25, -30], [25, 20]); await option(app, /^Done$/); });
      equal([o.shape.type, o.stitch.type, o.shape.rungs.length], ['column', 'satin', 8], 'the ring');
      near(box(outlines(o)[0]), [-25, -30, 25, 20], 'its outside');
      near(inner(o), [-21, -26, 21, 16], 'its inside');
      ok((await stitches(app)) > 200, 'it is sewn');
      await app.press(/^Undo/);

      await pick(app, 'ring');
      o = await add(app, 'the ring with a tap for the width', async () => { await dragAt(app, [-25, -30], [25, 20]); await tapAt(app, [15, -5]); });
      near(inner(o), [-15, -20, 15, 10], 'the inside through the finger');
    },
  },
  {
    name: 'Line, open shape and satin line by points',
    async run(app) {
      await intoEditor(app);
      const zigzag = [[-35, 10], [-12, -25], [12, 10], [35, -25]];
      for (const [tool, stitch] of [['line', 'run'], ['openShape', 'run'], ['satin', 'satin']]) {
        await pick(app, tool);
        await tapAt(app, ...zigzag);
        await option(app, /^Cancel$/);
        ok(!(await offers(app, /^Done$/)), 'nothing to finish after Cancel');
        const o = await add(app, `the ${tool}`, async () => { await tapAt(app, ...zigzag); await option(app, /^Done$/); });
        near(outlines(o)[0], zigzag, `points of the ${tool}`);
        equal([o.shape.path.subpaths[0].closed, o.stitch.type], [false, stitch], `the ${tool} is open`);
        ok((await stitches(app)) > 20, 'it is sewn');
        await app.press(/^Undo/);
      }

      // a point can be moved before the line is done, and the first point closes it
      await pick(app, 'line');
      let o = await add(app, 'the closed line', async () => {
        await tapAt(app, [-30, 15], [0, -30], [30, 15]);
        await dragAt(app, [0, -30], [-20, -25]);
        await tapAt(app, [-30, 15]);
      });
      near(outlines(o)[0], [[-30, 15], [-20, -25], [30, 15]], 'the triangle');
      equal(o.shape.path.subpaths[0].closed, true, 'closed');
      await app.press(/^Undo/);

      await pick(app, 'satin');
      o = await add(app, 'the closed satin line', () => tapAt(app, [-30, 15], [0, -30], [30, 15], [-30, 15]));
      equal([o.shape.path.subpaths[0].closed, o.shape.path.subpaths[0].nodes.length, o.stitch.type], [true, 3, 'satin'], 'closed, points and stitch');
      await app.press(/^Undo/);

      // curves
      await pick(app, 'openShape');
      await option(app, /^Curve$/);
      o = await add(app, 'the curve', async () => { await tapAt(app, ...zigzag); await option(app, /^Done$/); });
      ok(o.shape.path.subpaths[0].nodes.slice(1, 3).every((n) => n.kind !== 'corner' && n.h_in && n.h_out), 'the points in the middle are curves');
      await pick(app, 'openShape');
      await option(app, /^Corner$/);
    },
  },
  {
    name: 'A finger takes back the last point',
    async run(app) {
      await intoEditor(app);
      const places = [[-30, 10], [-15, -25], [0, 10], [15, -25], [30, 10], [35, -25]];
      const faults = [];
      for (const [tool, points] of [['line', 4], ['satin', 4], ['openShape', 4], ['closedShape', 4], ['pen', 4], ['column', 6], ['hole', 4], ['manual', 4]]) {
        await rectangle(app, [-38, 16], [38, 22]);
        const { objects } = await design(app);
        if (tool === 'hole') await beside(app); // else it cuts a hole into the selected rectangle
        if (tool === 'pen') await command(app, 'tool.pen');
        else await pick(app, tool);
        await tapAt(app, ...places.slice(0, points));
        const back = /undo|back|last point/i;
        for (const bar of ['.k-tool-options button:not(:disabled)', '.k-topbar button:not(:disabled)']) if (await app.has(back, bar)) { await app.press(back, bar); break; }
        await sleep(500);
        const now = (await design(app)).objects;
        if (now.length < objects.length) faults.push(`${tool}: the rectangle went instead`);
        else if (!(await offers(app, /^Done$/))) faults.push(`${tool}: cannot be finished`);
        else {
          await option(app, /^Done$/);
          await until('the object', async () => (await design(app)).objects.length > objects.length);
          const o = (await design(app)).objects.at(-1);
          const n = o.shape.points?.length ?? outlines(o).flat().length;
          const left = tool === 'column' ? points - 2 : points - 1; // a column keeps pairs only
          if (n !== left) faults.push(`${tool}: ${n} points instead of ${left}`);
        }
        await pick(app, 'select');
        await empty(app);
      }
      equal(faults, [], 'faults');
    },
  },
  {
    name: 'Closed shape by points and Fill with holes',
    async run(app) {
      await intoEditor(app);
      const outline = [[-38, -30], [38, -30], [38, 18], [-38, 18]], hole = [[-20, -18], [20, -18], [0, 8]];
      await pick(app, 'closedShape');
      const shape = await add(app, 'closing at the first point', () => tapAt(app, ...outline, outline[0]));
      near(outlines(shape)[0], outline, 'the outline');
      equal([shape.shape.path.subpaths[0].closed, shape.stitch.type], [true, 'fill'], 'closed and filled');
      await undo(app, 0);
      await pick(app, 'closedShape');
      await add(app, 'closing with Done', async () => { await tapAt(app, ...outline); await option(app, /^Done$/); });
      const full = await stitches(app);

      await pick(app, 'select');
      await tapAt(app, [-30, 10]);
      await pick(app, 'hole');
      let [o, ...more] = await change(app, 'the hole', () => tapAt(app, ...hole, hole[0]));
      equal([more.length, outlines(o).length], [0, 2], 'one object with two outlines');
      near(outlines(o)[1], hole, 'the hole');
      const rest = await stitches(app);
      ok(rest < full * 0.95, `fewer stitches with a hole (${full} to ${rest})`);

      // without a shape: the outline first, then its hole
      await undo(app, 1);
      await undo(app, 0);
      await pick(app, 'hole');
      await add(app, 'the outline', () => tapAt(app, ...outline, outline[0]));
      await pick(app, 'select');
      await tapAt(app, [-30, 10]);
      await pick(app, 'hole');
      [o] = await change(app, 'its hole', () => tapAt(app, ...hole, hole[0]));
      equal(outlines(o).length, 2, 'outlines');
    },
  },
  {
    name: 'Fill with holes and Appliqué have Done and Cancel',
    upright: true,
    async run(app) {
      await intoEditor(app);
      const faults = [];
      for (const tool of app.kind === 'browser' ? ['hole'] : ['hole', 'applique']) {
        await pick(app, tool);
        await tapAt(app, [-20, -18], [20, -18], [0, 8]);
        if (!(await offers(app, /^Done$/)) || !(await offers(app, /^Cancel$/))) faults.push(tool);
      }
      equal(faults, [], 'tools without Done and Cancel');
    },
  },
  {
    name: 'Picking the pen closes its group',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await pick(app, 'pen');
      await tapAt(app, [-20, 20], [20, 20]);
      await option(app, /^Done$/);
      await until('the line', async () => (await design(app)).objects.length === 1);
    },
  },
  {
    name: 'Appliqué: drawn by points and from a shape',
    on: ['android', 'ios'],
    async run(app) {
      await intoEditor(app);
      const outline = [[-30, -25], [30, -25], [0, 15]];
      await pick(app, 'applique');
      const o = await add(app, 'the appliqué', () => tapAt(app, ...outline, outline[0]));
      equal(o.stitch.type, 'applique', 'the stitch');
      near(outlines(o)[0], outline, 'the outline');
      ok((await stitches(app)) > 100, 'it is sewn');
      await undo(app, 0);
      await rectangle(app, [-30, -25], [30, 15]);
      await pick(app, 'applique');
      const [made] = await change(app, 'the shape as an appliqué', () => option(app, /^Make the selected shape an appliqué$/));
      equal(made.stitch.type, 'applique', 'the stitch of the shape');
    },
  },
  {
    name: 'Digitize region: a tap on a colour of the picture',
    on: ['android', 'ios'],
    start: { files: [drawPicture('region.png')] },
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'file.addBackdrop'), 'a tracing image can be added');
      await app.pickFile(/^region/);
      await until('the tracing image', async () => (await design(app)).backdrop, 30000);
      await pick(app, 'region');
      const objects = await change(app, 'the leaf', () => tapAt(app, [0, 0]));
      const d = await design(app);
      const [r, g, b] = d.palette[objects[0].thread].color.match(/\w\w/g).map((h) => parseInt(h, 16));
      ok(g > r && g > b, `a green thread for the green leaf, not ${r}, ${g}, ${b}`);
      const [x0, y0, x1, y1] = box(objects.filter((o) => o.shape.path || o.shape.rail_a).flatMap((o) => outlines(o).flat()));
      ok(x0 < -5 && y0 < -10 && x1 > 5 && y1 > 10 && x1 - x0 < 60, `the leaf only: ${[x0, y0, x1, y1]}`);
      ok((await stitches(app)) > 100, 'it is sewn');
    },
  },
  {
    name: 'Pen with curves and freehand',
    async run(app) {
      await intoEditor(app);
      const curve = async () => { await tapAt(app, [-35, 10]); await dragAt(app, [0, -15], [18, -15]); await tapAt(app, [35, 10]); };
      ok(await command(app, 'tool.pen'), 'the pen'); // its button in the bar: see "Picking the pen"
      await curve();
      await option(app, /^Cancel$/);
      let o = await add(app, 'the pen line', async () => { await curve(); await option(app, /^Done$/); });
      near(outlines(o)[0], [[-35, 10], [0, -15], [35, 10]], 'its points');
      const [, middle] = o.shape.path.subpaths[0].nodes;
      near([[middle.h_in.x, middle.h_in.y], [middle.h_out.x, middle.h_out.y]], [[-18, -15], [18, -15]], 'both handles of the pulled point');
      equal(o.shape.path.subpaths[0].closed, false, 'open');
      await undo(app, 0);
      ok(await command(app, 'tool.pen'), 'the pen');
      o = await add(app, 'the pen shape', async () => { await curve(); await tapAt(app, [-35, 10]); });
      equal([outlines(o)[0].length, o.shape.path.subpaths[0].closed], [3, true], 'three points and closed');
      await undo(app, 0);

      await pick(app, 'freehand');
      o = await add(app, 'the freehand line', () => dragAt(app, [-35, 10], [35, -25]));
      const line = outlines(o)[0];
      near([line[0], line.at(-1)], [[-35, 10], [35, -25]], 'from where to where the finger went', 3);
      equal(o.shape.path.subpaths[0].closed, false, 'open');
      ok((await stitches(app)) > 20, 'it is sewn');
      await undo(app, 0);
      if (app.kind === 'ios') return; // its finger only draws straight lines
      await pick(app, 'freehand');
      o = await add(app, 'the freehand loop', () => loop(app, [0, -5], 25));
      near(box(outlines(o)[0]), [-25, -30, 25, 20], 'the loop', 3);
      equal(o.shape.path.subpaths[0].closed, true, 'an end at its start closes it');
    },
  },
  {
    name: 'Points placed one right after the other are all there',
    async run(app) {
      await intoEditor(app);
      const places = [[-30, -20], [-15, 5], [0, -20], [15, 5], [30, -20]];
      await pick(app, 'line');
      const line = await add(app, 'the line', async () => {
        await app.taps(await Promise.all(places.map((p) => at(app, p))));
        await option(app, /^Done$/);
      });
      near(outlines(line)[0], places, 'its points');
    },
  },
  {
    name: 'Satin column with two rails and manual stitches',
    async run(app) {
      await intoEditor(app);
      const a = [[-35, -20], [0, -28], [35, -20]], b = [[-35, 5], [0, -5], [35, 5]];
      const places = a.flatMap((p, i) => [p, b[i]]);
      await pick(app, 'column');
      await tapAt(app, ...places.slice(0, 3));
      await option(app, /^Cancel$/);
      let o = await add(app, 'the column', async () => { await tapAt(app, ...places); await option(app, /^Done$/); });
      equal([o.shape.type, o.stitch.type, o.shape.rungs.length], ['column', 'satin', 3], 'the column');
      near(outlines(o)[0], a, 'its first rail');
      near(outlines(o)[1], b, 'its second rail');
      ok((await stitches(app)) > 150, 'it is sewn');
      await undo(app, 0);

      const needle = [[-30, 10], [-20, -20], [0, 10], [20, -20]];
      await pick(app, 'manual');
      await option(app, /^Single$/);
      o = await add(app, 'the manual stitches', async () => { await tapAt(app, ...needle); await option(app, /^Done$/); });
      equal([o.shape.type, o.stitch.type], ['points', 'manual'], 'manual stitches');
      near(o.shape.points.map((p) => [p.x, p.y]), needle, 'the needle points');
      await undo(app, 0);
      await pick(app, 'manual');
      await option(app, /^Triple$/);
      o = await add(app, 'the triple stitches', async () => { await tapAt(app, ...needle); await option(app, /^Done$/); });
      equal(o.shape.points.length, 10, 'needle points of three triple stitches');
    },
  },
  {
    name: 'Reshape: move, add, curve, handle and delete a point',
    async run(app) {
      await intoEditor(app);
      const start = await rectangle(app, [-35, -28], [30, 15]);
      await pick(app, 'nodes');
      let [o] = await change(app, 'moving a corner', () => dragAt(app, [30, 15], [18, 5]));
      near(outlines(o)[0].filter((p) => p[1] > 0), outlines(start)[0].filter((p) => p[1] > 0).map((p) => (p[0] > 0 ? [18, 5] : p)), 'the corners below');
      [o] = await change(app, 'a tap on the edge', () => tapAt(app, [-5, -28]));
      equal(outlines(o)[0].length, 5, 'points');
      const added = () => o.shape.path.subpaths[0].nodes.find((n) => Math.abs(world(o, n.p)[0] + 5) < 4);
      ok(added(), 'the new point is where the finger was');
      await tapAt(app, [-5, -28]);
      [o] = await change(app, 'turning it into a curve', () => menuAt(app, [-5, -28], /^Curve point/));
      const before = added();
      ok(before.kind !== 'corner' && before.h_in && before.h_out, 'it is a curve point');

      await tapAt(app, [-5, -28]);
      const h = world(o, before.h_out);
      [o] = await change(app, 'pulling its handle', () => dragAt(app, h, [h[0], h[1] + 10]));
      near([world(o, added().h_out)], [[h[0], h[1] + 10]], 'the handle');
      await tapAt(app, [-5, -28]);
      [o] = await change(app, 'deleting it', () => menuAt(app, [-5, -28], /^Delete points/));
      equal(outlines(o)[0].length, 4, 'points after deleting');
      await option(app, /^Done$/);
      await until('the end of reshaping', async () => !(await marks(app, '.k-reshape-node')));
    },
  },
  {
    name: 'Text tool: tap, type, find it there',
    async run(app) {
      await intoEditor(app);
      await pick(app, 'text');
      await tapAt(app, [-20, -10]);
      await until('the new text', async () => (await design(app)).objects.length === 1);
      await until('the text box with the focus', () => app.typing());
      await app.settle();
      await app.key('a', { ctrl: true });
      await app.type('Ada');
      await app.press(/^Done$/);
      const [o] = await until('the typed text', async () => { const { objects } = await design(app); return objects[0]?.shape.text === 'Ada' && objects; });
      near([world(o, { x: 0, y: 0 })], [[-20, -10]], 'where the finger was');
      equal(o.stitch.type, 'satin', 'the stitch');
      ok((await stitches(app)) > 100, 'it is sewn');
      await empty(app);
      await app.press(/^Redo/);
      await sleep(500);
      if ((await design(app)).objects[0]?.shape.text !== 'Ada') await app.press(/^Redo/); // placing and typing are two steps
      await until('the text after Redo', async () => JSON.stringify((await design(app)).objects) === JSON.stringify([o]));
    },
  },
  {
    name: 'Measure, Knife and Mirror across a line',
    async run(app) {
      await intoEditor(app);
      const label = () => app.ev(`document.querySelector('.k-measure-label')?.textContent ?? ''`);
      await rectangle(app, [-36, -28], [-8, 12]);
      const before = await design(app);
      await pick(app, 'measure');
      await dragAt(app, [5, -20], [35, -20]);
      const [, mm] = (await until('the length', label)).match(/^([\d.]+)\s*mm/) ?? [];
      near([Number(mm)], [30], 'the measured length', 1);
      await dragAt(app, [10, -20], [10, 20]);
      await until('the next length', async () => /^(39|40|41)/.test(await label()));
      ok(/90/.test(await label()), `its angle: ${await label()}`);
      equal((await design(app)).objects, before.objects, 'the design');
      await pick(app, 'select');
      equal(await label(), '', 'the length after another tool');

      await tapAt(app, [-20, 5]);
      ok(await command(app, 'arrange.mirrorLine'), 'Mirror across a line');
      let objects = await change(app, 'the mirror', () => dragAt(app, [0, -32], [0, 22]));
      near(box(outlines(objects[0])[0]), [8, -28, 36, 12], 'the mirrored rectangle');

      await pick(app, 'knife');
      objects = await change(app, 'the cut', () => dragAt(app, [22, -34], [22, 22]));
      near(objects.map((o) => box(outlines(o)[0])).sort((a, b) => a[0] - b[0]), [[8, -28, 22, 12], [22, -28, 36, 12]], 'two halves');
      await pick(app, 'knife');
      await tapAt(app, [-2, -8], [38, -8]);
      await option(app, /^Cancel$/);
      objects = await change(app, 'a cut by points', async () => { await tapAt(app, [-2, -8], [38, -8]); await option(app, /^Done$/); });
      equal(objects.length, 4, 'pieces');
      await tapAt(app, [-38, -30], [-10, -30]);
      await option(app, /^Done$/);
      await until('the word that nothing was cut', () => app.has(/./, '.k-toast'));
      equal((await design(app)).objects.length, 4, 'pieces after a cut beside them');
    },
  },
  {
    name: 'Eyedropper: the thread of a shape for the next one',
    async run(app) {
      await intoEditor(app);
      const thread = () => app.ev(`Number(document.querySelector('.k-thread-swatch').textContent) - 1`);
      const choose = async (n) => { await app.press(/./, '.k-thread-swatch'); await app.press(new RegExp(`^${n + 1}\\.`), '.k-palette-popover .k-swatch'); await until('the thread', async () => (await thread()) === n); };
      const first = await rectangle(app, [-38, -28], [-8, 12]);
      await beside(app);
      await choose((first.thread + 2) % 3);
      const second = await rectangle(app, [8, -28], [38, 12]);
      ok(second.thread !== first.thread, 'two threads');
      const before = (await design(app)).objects;
      await pick(app, 'eyedropper');
      await tapAt(app, [-23, -8]);
      await until('the thread of the first shape', async () => (await thread()) === first.thread);
      await tapAt(app, [23, -8]);
      await until('the thread of the second shape', async () => (await thread()) === second.thread);
      await tapAt(app, [-23, -8]);
      await until('the thread of the first shape again', async () => (await thread()) === first.thread);
      equal((await design(app)).objects, before, 'the shapes');
      equal((await rectangle(app, [-20, 14], [20, 22])).thread, first.thread, 'the thread of the next shape');
    },
  },
  {
    name: 'Stamp: press a shape into a fill',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await rectangle(app, [-38, -30], [10, 18]);
      await pick(app, 'star');
      await dragAt(app, [18, -20], [38, 0]);
      await until('the star', async () => (await design(app)).objects.length === 2);
      ok(await command(app, 'tool.stamp'), 'the stamp');
      const before = await stitches(app);
      const objects = await change(app, 'stamping', () => dragAt(app, [28, -10], [-14, -6]));
      equal([objects.length, objects[0].stitch.stamps?.length], [1, 1], 'one fill with one stamp');
      ok(before !== (await stitches(app)), 'the stitches change');
    },
  },
  {
    name: 'Angle lines, Guide curves and Split lines on a fill',
    async run(app) {
      await intoEditor(app);
      await rectangle(app, [-36, -30], [36, 16]);
      const middle = [0, -4];
      await pick(app, 'angleLines');
      let [o] = await change(app, 'the angle line', () => dragAt(app, [-20, -20], [-8, 6]));
      near(o.angle_lines[0].map((p) => world(o, p)), [[-20, -20], [-8, 6]], 'the angle line');
      [o] = await change(app, 'the second angle line', () => dragAt(app, [10, 6], [22, -20]));
      equal(o.angle_lines.length, 2, 'angle lines');
      [o] = await change(app, 'moving an end', () => dragAt(app, [22, -20], [26, 0]));
      near([world(o, o.angle_lines[1][1])], [[26, 0]], 'the moved end');

      for (const [tool, list] of [['guideCurves', 'guide_curves'], ['splitLines', 'split_lines']]) {
        await pick(app, 'select');
        await beside(app);
        await tapAt(app, middle);
        ok(await command(app, `tool.${tool}`), tool);
        const plain = await stitches(app);
        [o] = await change(app, `the first of ${tool}`, () => dragAt(app, [-30, -16], [30, -16]));
        equal(o.stitch[list].length, 1, `lines of ${tool}`);
        const ends = o.stitch[list][0].subpaths[0].nodes.map((n) => world(o, n.p));
        near([ends[0], ends.at(-1)], [[-30, -16], [30, -16]], `the line of ${tool}`);
        ok((await stitches(app)) !== plain, `${tool} changes the stitches`);
        [o] = await change(app, `the second of ${tool}`, () => dragAt(app, [-30, 8], [30, 8]));
        equal(o.stitch[list].length, 2, `lines of ${tool}`);
        await tapAt(app, [6, 8]);
        [o] = await change(app, `deleting one of ${tool}`, () => menuAt(app, [6, 8], /^Delete line/));
        equal(o.stitch[list].length, 1, `lines of ${tool} after deleting`);
        [o] = await change(app, `clearing ${tool}`, () => option(app, /^Clear$/));
        equal(o.stitch[list]?.length ?? 0, 0, `lines of ${tool} after Clear`);
        await option(app, /^Done$/);
      }
    },
  },
  {
    name: 'One angle line can be taken away again',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await rectangle(app, [-36, -30], [36, 16]);
      await pick(app, 'angleLines');
      await dragAt(app, [-20, -20], [-8, 6]);
      await dragAt(app, [10, 6], [22, -20]);
      await until('two angle lines', async () => (await design(app)).objects[0].angle_lines?.length === 2);
      await tapAt(app, [16, -7]);
      const [o] = await change(app, 'deleting the line', () => menuAt(app, [16, -7], /^Delete line/));
      equal(o.angle_lines.length, 1, 'angle lines');
    },
  },
  {
    name: 'Adjust letters and Envelope',
    async run(app) {
      await intoEditor(app);
      const kasnak = await letters(app);
      let [o] = await change(app, 'moving a letter', () => pull(app, '.k-letter-handle', 2, [0, -6]));
      const [moved, ...others] = o.shape.glyph_overrides;
      equal([others.length, moved.index, moved.scale, moved.rotation_deg], [0, 2, 1, 0], 'only the third letter, only moved');
      near([moved.offset.x, moved.offset.y], [0, -6], 'its way up', 1);
      ok(await app.has(/Letter “s”/, '.k-lt-chip, .k-lt-chip *'), 'its name in the bar');
      const turned = (await change(app, 'turning it', () => pull(app, '.k-letter-rotate', 0, [6, 6])))[0].shape.glyph_overrides[0];
      ok(turned.rotation_deg > 10 && turned.scale === 1, `turned to the right: ${turned.rotation_deg}°`);
      [o] = await change(app, 'Reset all letters', () => option(app, /^Reset all letters$/));
      equal(o.shape.glyph_overrides?.length ?? 0, 0, 'letters after the reset');
      await option(app, /^Done$/);

      ok(await command(app, 'edit.envelope'), 'Envelope');
      const hide = '.k-fn-header button[aria-label="Hide the function panel"]'; // the panel may lie over the text or above the screen, see the next scenario
      await sleep(500);
      if (await app.has(/./, hide)) await app.press(/./, hide);
      [o] = await change(app, 'the envelope', () => pull(app, '.k-envelope-point', 0, [-6, -8]));
      ok(o.envelope && o.shape.text === kasnak.shape.text, 'the text has an envelope');
      [o] = await change(app, 'Remove envelope', () => option(app, /^Remove envelope$/));
      ok(!o.envelope, 'the envelope is gone');
      await option(app, /^Done$/);
      await until('the end of the envelope', async () => !(await marks(app, '.k-envelope-point')));
    },
  },
  {
    name: "The envelope's panel is on the screen and its points are free",
    async run(app) {
      await intoEditor(app);
      await letters(app);
      ok(await command(app, 'edit.envelope'), 'Envelope');
      await sleep(1000);
      const covered = [];
      for (let i = 0; i < 8; i++) await free(app, await mark(app, '.k-envelope-point', i), `point ${i}`).catch((e) => covered.push(e.message));
      if (!(await app.has(/./, '.k-fn-header button'))) covered.push('the panel is not on the screen');
      equal(covered, [], 'points under something');
    },
  },
  {
    name: 'A letter in hand can be moved, and the next one taken',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await letters(app);
      const faults = [];
      for (const nth of [0, 2, 3]) {
        await app.tap(...(await mark(app, '.k-letter-handle', nth)));
        const [o] = await change(app, 'moving the letter', () => pull(app, '.k-letter-handle', nth, [0, -6]));
        const moved = o.shape.glyph_overrides;
        if (moved.length !== 1 || moved[0].index !== nth || moved[0].scale !== 1 || Math.abs(moved[0].offset.y + 6) > 1) faults.push([nth, moved]);
        await app.press(/^Undo/);
        await until('the step back', async () => !(await design(app)).objects[0].shape.glyph_overrides?.length);
      }
      equal(faults, [], 'letters that did something else');
    },
  },
  {
    name: 'Fill brush, Path eraser, Join brush and Smooth brush',
    async run(app) {
      await intoEditor(app);
      await pick(app, 'fillBrush');
      const dab = await add(app, 'one stroke', () => dragAt(app, [-30, -20], [30, -20]));
      near(box(outlines(dab)[0]), [-33, -23, 33, -17], 'the stroke, 6 mm wide');
      equal(dab.stitch.type, 'fill', 'its stitch');
      const [cross, ...more] = await change(app, 'a stroke across it', () => dragAt(app, [0, -32], [0, 10]));
      equal(more.length, 0, 'the strokes grow together');
      near(box(outlines(cross).flat()), [-33, -35, 33, 13], 'the cross');
      await undo(app, 1);
      await undo(app, 0);

      await pick(app, 'line');
      await add(app, 'the line', async () => { await tapAt(app, [-35, -10], [35, -10]); await option(app, /^Done$/); });
      await pick(app, 'pathEraser');
      let objects = await change(app, 'the eraser', () => dragAt(app, [0, -25], [0, 10]));
      const ends = () => objects.flatMap((o) => outlines(o)).map((l) => box(l)).sort((a, b) => a[0] - b[0]);
      near(ends(), [[-35, -10, -3, -10], [3, -10, 35, -10]], 'the two pieces');
      await pick(app, 'joinBrush');
      objects = await change(app, 'the join brush', () => dragAt(app, [-5, -10], [5, -10]));
      near(ends(), [[-35, -10, 35, -10]], 'one line again');

      // seven points where two are enough
      await pick(app, 'select');
      await tapAt(app, [20, -10]);
      const many = [-36, -24, -12, 0, 12, 24, 36].map((x) => [x, 12]);
      await pick(app, 'openShape');
      const line = await add(app, 'the line of many points', async () => {
        for (const p of many) { await tapAt(app, p); await sleep(400); } // two quick taps side by side would end the line
        await option(app, /^Done$/);
      });
      equal(outlines(line)[0].length, 7, 'its points');
      await pick(app, 'smoothBrush');
      await number(app, 'Size', 12);
      objects = await change(app, 'the smooth brush', () => dragAt(app, [-36, 12], [36, 12]));
      const smooth = outlines(objects.find((o) => o.id === line.id))[0];
      ok(smooth.length < 7, `fewer points after smoothing: ${smooth.length}`);
      near([smooth[0], smooth.at(-1)], [many[0], many.at(-1)], 'its ends stay');
      equal(objects.length, 2, 'objects');
    },
  },
  {
    name: 'Shape builder: merge and take apart',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await rectangle(app, [-36, -28], [6, 0]);
      await rectangle(app, [-6, -14], [36, 14]);
      await build(app);
      let objects = await change(app, 'merging', () => dragAt(app, [-25, -20], [25, 5]));
      equal(objects.length, 1, 'one shape');
      near(box(outlines(objects[0]).flat()), [-36, -28, 36, 14], 'as large as both');
      await undo(app, 2);
      await build(app);
      objects = await change(app, 'a tap on the overlap', () => tapAt(app, [0, -7]));
      ok(objects.some((o) => { const b = box(outlines(o).flat()); return Math.abs(b[0] + 6) < 2.5 && Math.abs(b[2] - 6) < 2.5; }), 'the overlap is a shape of its own');
    },
  },
  {
    name: 'Shape builder takes an area away',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await rectangle(app, [-36, -28], [6, 0]);
      await rectangle(app, [-6, -14], [36, 14]);
      await build(app);
      const remove = /remove|take away|subtract/i;
      ok(await offers(app, remove), 'a way to remove an area');
      await option(app, remove);
      const objects = await change(app, 'removing the overlap', () => tapAt(app, [0, -7]));
      equal(objects.length, 2, 'shapes');
    },
  },
  {
    name: 'The comment box stays open after the tap',
    async run(app) {
      await intoEditor(app);
      const faults = [];
      for (let i = 0; i < 6; i++) {
        await pick(app, 'comment');
        await tapAt(app, [-20 + i * 5, -10]);
        await sleep(800);
        if (!(await app.typing())) faults.push(i);
        else { await app.type('Blue'); await app.press(/^Save$/, '.k-comment-pop button'); }
      }
      equal(faults, [], 'taps without a comment box');
    },
  },
  {
    name: 'Comment: write, move, open and delete it',
    async run(app) {
      await intoEditor(app);
      const o = await rectangle(app, [-5, -25], [30, 10]);
      const comments = async () => (await design(app)).comments ?? [];
      const write = async (text) => { await until('the comment box', () => app.typing()); await app.settle(); await app.type(text); await app.press(/^Save$/, '.k-comment-pop button'); };
      await pick(app, 'comment');
      // the box may close at once, see "The comment box stays open"
      await until('the comment box', async () => { await tapAt(app, [-25, -10]); await sleep(500); return app.typing(); }, 40000);
      await write('Blue here');
      const [made] = await until('the comment', async () => (await comments()).length === 1 && comments());
      equal([made.text, made.object ?? null], ['Blue here', null], 'the comment');
      near([[made.at.x, made.at.y]], [[-25, -10]], 'its place');
      await app.press(/^Undo/);
      await until('no comment after Undo', async () => !(await comments()).length);
      await app.press(/^Redo/);
      await until('the comment after Redo', async () => (await comments()).length === 1);

      await pick(app, 'select');
      const pin = async () => { const b = await app.box('.k-comment-pin'); return [b.x + b.w / 2, b.y + b.h / 2]; };
      const [x, y] = await pin(), mm = await zoom(app);
      await app.drag(x, y, x + 35 * mm, y);
      const moved = await until('the moved comment', async () => { const [c] = await comments(); return c.at.x > 5 && c; });
      equal(moved.object, o.id, 'on the shape it belongs to the shape');
      await app.tap(...(await pin()));
      await until('its text', () => app.ev(`document.querySelector('.k-comment-pop textarea')?.value === 'Blue here'`));
      await app.press(/^Delete$/, '.k-comment-pop button');
      await until('no comment', async () => !(await comments()).length);
      equal((await design(app)).objects, [o], 'the shape');
    },
  },
];
