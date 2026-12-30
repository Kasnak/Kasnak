// Every command of the Edit, Arrange and Shape menus that tools.mjs and journeys.mjs do not use: each one run by
// finger from the command palette on a design made for it, judged by the design it leaves, and taken back with Undo.
// Places are millimetres of the design (the 100 × 100 hoop, its middle is 0, 0).
import { fileURLToPath } from 'node:url';
import { ok, sleep, until } from '../page.mjs';
import { addText, command, design, draw, emptySpot, intoEditor, stitches } from '../steps.mjs';

// ---------------------------------------------------------------- the finger, in millimetres

const pixels = (app, [x, y]) => app.ev(`(() => { const m = document.querySelector('.k-canvas-overlay > g[transform]').getScreenCTM(); return [m.a * ${x} + m.e, m.d * ${y} + m.f]; })()`);
/** Is the canvas there for a finger, with no bar, button or message over it? */
const free = (app, [x, y]) => app.ev(`!!document.elementFromPoint(${x}, ${y})?.matches('.k-canvas, .k-canvas > canvas, .k-canvas > svg, .k-canvas > svg *')`);
const at = async (app, place) => {
  const p = await pixels(app, place);
  await until(`${place} mm to be free for a finger`, () => free(app, p), 9000);
  return p;
};
const tapAt = async (app, place) => app.tap(...(await at(app, place)));
const dragAt = async (app, from, to, o) => app.drag(...(await at(app, from)), ...(await pixels(app, to)), o);
/** Draw a shape from corner to corner. */
async function shape(app, tool, x0, y0, x1, y1) {
  const c = await app.box('.k-canvas');
  const part = async (p) => { const [x, y] = await pixels(app, p); return [(x - c.x) / c.w, (y - c.y) / c.h]; };
  return draw(app, tool, [...(await part([x0, y0])), ...(await part([x1, y1]))]);
}
/** Draw a line from point to point. */
async function points(app, tool, ...places) {
  const { length } = (await design(app)).objects;
  ok(await command(app, tool), `${tool} is available`);
  for (const p of places) await tapAt(app, p);
  await app.press(/^Done$/, '.k-tool-options button');
  return until(`the line of ${tool}`, async () => { const { objects } = await design(app); return objects.length > length && objects.at(-1); });
}
/** Give the selection (and what is drawn next) the thread with this number. */
async function thread(app, n) {
  await app.press(/./, '.k-thread-swatch');
  await app.press(new RegExp(`^${n}\\.`), '.k-palette-popover button');
  await app.key('Escape');
}

// ---------------------------------------------------------------- the design

const world = (o, p) => { const [a, b, c, d, e, f] = o.transform ?? [1, 0, 0, 1, 0, 0]; return [a * p.x + c * p.y + e, b * p.x + d * p.y + f]; };
/** The points of a shape in the design, per outline. */
const outlines = (o) => (o.shape.path?.subpaths ?? [...o.shape.rail_a.subpaths, ...o.shape.rail_b.subpaths]).map((s) => s.nodes.map((n) => world(o, n.p)));
/** Left, top, right and bottom. */
const box = (o) => [Math.min, Math.max].flatMap((f) => [0, 1].map((i) => f(...outlines(o).flat().map((p) => p[i]))));
const width = (o) => box(o)[2] - box(o)[0];
const height = (o) => box(o)[3] - box(o)[1];
const middle = (o) => { const [l, t, r, b] = box(o); return [(l + r) / 2, (t + b) / 2]; };
/** The area inside straight edges, in mm². */
const area = (points) => Math.abs(points.reduce((sum, [x, y], i) => { const [u, v] = points[(i + 1) % points.length]; return sum + (x * v - u * y) / 2; }, 0));
const ids = (objects) => objects.map((o) => o.id);
const round = (v) => (Array.isArray(v) ? v.map(round) : Math.round(v * 100) / 100);
/** Numbers, or lists of them, that must agree to a twentieth of a millimetre. */
const near = (value, expected, what, tolerance = 0.05) => {
  const [a, b] = [[value].flat(9), [expected].flat(9)];
  ok(a.length === b.length && a.every((v, i) => Math.abs(v - b[i]) <= tolerance), `${what}: ${JSON.stringify(round(value))} instead of ${JSON.stringify(round(expected))}`);
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/** Like `equal` of page.mjs, but it tells where two long lists of objects begin to differ. */
function equal(value, expected, what) {
  if (same(value, expected)) return;
  const [a, b] = [value, expected].map((v) => JSON.stringify(v) ?? 'nothing');
  const first = Math.max(0, [...a].findIndex((c, i) => c !== b[i]) - 80);
  throw new Error(`${what}: ${a.slice(first, first + 200)} instead of ${b.slice(first, first + 200)}`);
}

// ---------------------------------------------------------------- what is selected

/** The selected objects by their number in the sewing order, read from the marks on the canvas. */
async function selected(app) {
  const marks = await app.ev(`[...document.querySelectorAll('.k-canvas-overlay :is(.k-outline-selected, .k-outline-locked)')].map((e) => { const b = e.getBBox(); return [b.x, b.y, b.x + b.width, b.y + b.height]; })`);
  const boxes = (await design(app)).objects.map(box);
  const far = (a, b) => Math.hypot(...a.map((v, i) => v - b[i]));
  return marks.map((m) => boxes.map((b, i) => [far(m, b), i]).sort((a, b) => a[0] - b[0])[0][1]).sort((a, b) => a - b);
}
/** A tap beside every shape takes the selection away. */
async function none(app) {
  // the far ones first: a small design on the screen is within reach of a finger beside it
  for (const place of [[-140, 60], [140, -60], [-46, 22], [46, -36], [46, 22], [-46, -36], [0, 24]]) {
    const p = await pixels(app, place);
    if (!(await free(app, p))) continue;
    await app.tap(...p);
    if (!(await selected(app)).length) return;
  }
  throw new Error('a tap beside the shapes does not take the selection away');
}
/** Where a finger meets an object: near the corner of an area (its middle may be a hole or under another shape), at a point of a line. */
const spot = (o) => (o.shape.path.subpaths[0].closed ? [box(o)[0] + 3, box(o)[1] + 3] : outlines(o)[0][Math.floor(outlines(o)[0].length / 2)]);
/** Select objects by their number: one with a tap, several with a frame drawn around them. */
async function select(app, which) {
  if (same(await selected(app), which)) return;
  await none(app);
  const { objects } = await design(app);
  if (which.length === 1) await tapAt(app, spot(objects[which[0]]));
  else if (which.length) {
    const boxes = which.map((i) => box(objects[i]));
    const edge = (i, f) => f(...boxes.map((b) => b[i]));
    await dragAt(app, [edge(0, Math.min) - 4, edge(1, Math.min) - 4], [edge(2, Math.max) + 3, edge(3, Math.max) + 3]);
  }
  await until(`objects ${which} to be selected`, async () => same(await selected(app), which), 4000).catch(async (e) => { throw new Error(`${e.message}, but it is ${await selected(app)}`); });
}

// ---------------------------------------------------------------- the screen

const told = (app, re) => until(`the message ${re}`, () => app.has(re, '.k-toast'), 4000);
/** The function panel that a command opened. */
const panel = (app, title) => until(`the panel ${title}`, () => app.has(title, '.k-fn-title'), 5000);
const inPanel = (app, re) => app.press(re, '.k-fn-panel button');
/** Type a number into a field of the panel. */
async function number(app, label, n, where = '.k-fn-panel') {
  const field = `${where} input[aria-label="${label}"]:not([type=range])`;
  await app.press(/./, field);
  await app.key('a', { ctrl: true });
  await app.type(String(n));
  await app.key('Enter');
  await until(`${label} ${n}`, () => app.ev(`parseFloat(document.querySelector('${field}').value) === ${n}`), 4000);
  if (await app.typing()) await app.tap(...(await emptySpot(app, where))); // puts the keyboard away
}

// ---------------------------------------------------------------- a table of commands

/** `command` with other words. */
async function listed(app, id, words) {
  await app.press(/^(Main )?menu$/i);
  await app.press(/^Help/, '[role=menuitem]');
  await app.press(/^Command palette/, '[role=menuitem]');
  await app.press(/./, '.k-palette-search input');
  await app.type(words);
  await app.press(/./, `[id="k-cmd-${id}"] .k-menu-label`);
  return true;
}
/** Press Undo until the design is `base` again. */
async function back(app, base) {
  for (let i = 0; i < 12; i++) {
    const now = await design(app);
    if (same(now, base)) return;
    await app.press(/^Undo/);
    await until('the step back', async () => !same(await design(app), now), 3000).catch(() => {});
  }
  throw new Error('Undo does not bring the first design back');
}
/**
 * Runs the commands of a table, each on the same design. An entry is its check, or an object:
 *   on      the objects to select first (numbers in the sewing order); left out = as it is
 *   prep    more to do before the command
 *   by      the words that find it in the command list, when they are not its name in COVERAGE.md
 *   then    what the person does after it: a choice in the panel it opened
 *   steps   how many steps of Undo that makes (1 when left out)
 *   still   the command must not change the design
 *   check   judges the objects after and before; the third argument has both designs and the app
 * After every entry Undo must give exactly the design from before. All failures are told together.
 */
async function each(app, table) {
  const base = await design(app);
  const wrong = [];
  for (const [name, entry] of Object.entries(table)) {
    const id = name.replace(/ .*/, ''); // the same command may come twice: "edit.reverseDirection of an area"
    const { on, prep, by, then, steps = 1, still, check } = typeof entry === 'function' ? { check: entry } : entry;
    try {
      if (on) await select(app, on);
      await prep?.(app);
      const was = await design(app);
      ok(await (by ? listed(app, id, by) : command(app, id)), 'it is switched on now');
      await then?.(app, was);
      const now = still ? await design(app) : await until('a change of the design', async () => { const d = await design(app); return !same(d, was) && d; }, 8000);
      await check(now.objects, was.objects, { app, now, was });
      if (still) equal(await design(app), was, 'the design, which must stay as it is');
      else {
        for (let i = 0; i < steps; i++) {
          equal(same(await design(app), was), false, `the design is back after ${i} of ${steps} steps`);
          const before = await design(app);
          await app.press(/^Undo/);
          await until('the step back', async () => !same(await design(app), before), 5000);
        }
        equal(await design(app), was, `the design after ${steps} × Undo`);
      }
    } catch (e) {
      wrong.push(`${name}: ${e.message}`);
      await app.shot(`${app.shots}-${name}.png`).catch(() => {});
      await app.key('Escape');
      await app.key('Escape');
    }
    if (await app.has(/^Close/, '.k-fn-panel button')) await app.press(/^Close/, '.k-fn-panel button');
    await back(app, base);
  }
  if (wrong.length) throw new Error(`${wrong.length} commands:\n  - ${wrong.join('\n  - ')}`);
}

// ---------------------------------------------------------------- four shapes

/** A phone keeps the properties in a sheet, a tablet beside the canvas. */
async function properties(app, open) {
  if (!(await app.ev(`!!document.querySelector('.k-sheetbar')`))) return;
  // not whether a finger can reach it: the bar is away as long as the keyboard is there
  if ((await app.ev(`document.querySelector('.k-sheetbar [aria-expanded=true]')?.innerText.trim() === 'Properties'`)) !== open) await app.press(/^Properties$/, '.k-sheetbar button');
}

/** Two rectangles of one size, a wide one, and a line: threads 1, 3, 3 and 4. */
async function four(app) {
  await intoEditor(app);
  await shape(app, 'tool.rect', -36, -30, -20, -18);
  await shape(app, 'tool.rect', -9, -13, 7, -1);
  await thread(app, 3);
  await shape(app, 'tool.rect', 13, 4, 38, 13);
  await points(app, 'tool.line', [-34, 8], [-14, 19]);
  await thread(app, 4);
  const { objects } = await design(app);
  equal(objects.map((o) => o.thread), [0, 2, 2, 3], 'the threads of the shapes');
}
const ALL = [0, 1, 2, 3];
/** The table entry of a command that changes only the sewing order: to these old numbers. */
const order = (on, to, more) => ({ on: [on].flat(), ...more, check: (now, was) => equal(now, to.map((i) => was[i]), 'the sewing order') });
/** The table entry of a command that only selects. */
const selects = (on, to, message) => ({
  on,
  still: true,
  async check(now, was, { app }) {
    await until(`objects ${to} to be selected`, async () => same(await selected(app), to), 3000).catch(async (e) => { throw new Error(`${e.message}, but it is ${await selected(app)}`); });
    if (message) await told(app, message);
  },
});
/** Every object keeps its size, and its place on the axis (0 = x, 1 = y) that the command leaves alone. */
const keeps = (now, was, axis) => {
  equal(ids(now), ids(was), 'the objects');
  near(now.map((o) => [width(o), height(o)]), was.map((o) => [width(o), height(o)]), 'the sizes');
  if (axis !== undefined) near(now.map((o) => middle(o)[axis]), was.map((o) => middle(o)[axis]), 'the other direction');
};
// The app goes by the sewn size, which is a few tenths larger than the drawn one: hence 0.2 and 0.5 mm.
/** All get the edge `i` (left, top, right, bottom) of the outermost one. */
const edges = (i, f) => ({ on: ALL, check: (now, was) => { near(now.map((o) => box(o)[i]), was.map(() => f(...was.map((o) => box(o)[i]))), 'the edges', 0.2); keeps(now, was, 1 - (i % 2)); } });
const centres = (axis) => ({
  on: ALL,
  check: (now, was) => {
    const all = was.map(box);
    const mid = (Math.min(...all.map((b) => b[axis])) + Math.max(...all.map((b) => b[axis + 2]))) / 2;
    near(now.map((o) => middle(o)[axis]), was.map(() => mid), 'the middles', 0.2);
    keeps(now, was, 1 - axis);
  },
});
const spread = (axis) => ({
  on: ALL,
  check: (now, was) => {
    const places = (list) => list.map((o) => middle(o)[axis]).sort((a, b) => a - b);
    const [before, after] = [places(was), places(now)];
    const step = (before[3] - before[0]) / 3;
    near(after, ALL.map((k) => before[0] + k * step), 'the middles');
    keeps(now, was, 1 - axis);
  },
});
const sizes = (w, h) => ({
  on: ALL,
  check: (now, was) => {
    near(now.map(width), was.map((o) => width(w ? was[3] : o)), 'the widths', 0.5);
    near(now.map(height), was.map((o) => height(h ? was[3] : o)), 'the heights', 0.5);
    near(now.map(middle), was.map(middle), 'the middles');
  },
});

const PLACES = {
  'arrange.left': edges(0, Math.min),
  'arrange.top': edges(1, Math.min),
  'arrange.right': edges(2, Math.max),
  'arrange.bottom': edges(3, Math.max),
  'arrange.hcenter': centres(0),
  'arrange.vcenter': centres(1),
  'arrange.distributeH': spread(0),
  'arrange.distributeV': spread(1),
  'arrange.sameWidth': sizes(true, false),
  'arrange.sameHeight': sizes(false, true),
  'arrange.sameSize': sizes(true, true),
};

const ORDER = {
  'arrange.orderForward': order(0, [1, 0, 2, 3]),
  'arrange.orderBackward': order(3, [0, 1, 3, 2]),
  'arrange.orderEnd': order(0, [1, 2, 3, 0]),
  // objects 1 and 2 have one thread: a block
  'arrange.blockForward': order(0, [1, 2, 0, 3]),
  'arrange.blockBackward': order(3, [0, 3, 1, 2]),
  'arrange.blockEnd': order(1, [0, 3, 1, 2]),
  'arrange.blockStart': order(2, [1, 2, 0, 3]),
  'arrange.clickOrder': order([], [0, 2, 1, 3], {
    async then(app, { objects }) {
      for (const i of [0, 3]) await tapAt(app, middle(objects[i]));
      await app.press(/^Undo last click$/, '.k-arr-bar button');
      await tapAt(app, middle(objects[2]));
      await app.press(/^Apply order$/, '.k-arr-bar button');
    },
  }),
  'arrange.clickOrderCancel': {
    on: [],
    still: true,
    async prep(app) {
      ok(await command(app, 'arrange.clickOrder'), 'the click order starts');
      await tapAt(app, middle((await design(app)).objects[2]));
      await until('one object clicked', () => app.has(/^Apply order$/, '.k-arr-bar button:not([disabled])'));
    },
    check: (now, was, { app }) => until('the end of the click order', async () => !(await app.ev(`!!document.querySelector('.k-arr-bar')`)), 3000),
  },
};
const GROUPS = {
  'arrange.group': {
    on: [0, 1],
    check(now, was, d) {
      equal(now, was, 'the objects');
      equal(d.now.groups.map((g) => g.members), [ids(was.slice(0, 2))], 'the members of the groups');
    },
  },
  'arrange.ungroup': {
    on: [0, 1],
    prep: async (app) => ok(await command(app, 'arrange.group'), 'a group'),
    check: (now, was, d) => equal([d.was.groups.length, d.now.groups?.length ?? 0, now.length], [1, 0, 4], 'groups before and after, objects'),
  },
};
const CHOOSING = {
  'edit.selectSameThread': selects([1], [1, 2], /^2 objects selected/),
  'edit.selectSameStitch': selects([0], [0, 1, 2], /^3 objects selected/),
  'edit.selectSameSize': selects([0], [0, 1], /^2 objects selected/),
  'edit.selectNext': selects([], [0]),
  'edit.selectPrevious': selects([2], [1]),
  'edit.extendNext': selects([1], [1, 2]),
  'edit.extendPrevious': selects([1], [0, 1]),
  'edit.hideUnselected': { on: [1], check: (now) => equal(now.map((o) => o.visible), [false, true, false, false], 'what is visible') },
  'edit.showAll': {
    on: [1],
    prep: async (app) => ok(await command(app, 'edit.hideUnselected'), 'the others are hidden'),
    check: (now, was) => equal([was, now].map((l) => l.filter((o) => o.visible).length), [1, 4], 'visible objects before and after'),
  },
  'edit.unlockAll': {
    on: [2],
    async prep(app) { await properties(app, true); await app.press(/^Lock$/, '.k-properties button'); await until('the lock', async () => (await design(app)).objects[2].locked); await properties(app, false); },
    check: (now, was) => equal([was, now].map((l) => l.filter((o) => o.locked).length), [1, 0], 'locked objects before and after'),
  },
};
const MOVES = {
  'shape.breakApart': {
    on: [0, 1],
    async prep(app) { ok(await command(app, 'shape.combine'), 'one object of two shapes'); await until('the one object', async () => (await design(app)).objects.length === 3); },
    check(now, was) {
      near(now.slice(0, 2).map(outlines), outlines(was[0]).map((o) => [o]), 'an object for each of its parts');
      equal([now.length, now.slice(2)], [4, was.slice(1)], 'the other objects');
    },
  },
  'edit.stepRepeat': {
    on: [0],
    async then(app) {
      await panel(app, /^Step and repeat$/);
      await number(app, 'Copies', 2);
      await number(app, 'Offset X', 20);
      await number(app, 'Offset Y', -4);
      await inPanel(app, /^Apply$/);
    },
    check(now, was) {
      equal([now.length, now[0].id, ids(now.slice(3))], [6, was[0].id, ids(was.slice(1))], 'the copies follow their original');
      const [x, y] = middle(was[0]);
      near(now.slice(0, 3).map(middle), [[x, y], [x + 20, y - 4], [x + 40, y - 8]], 'the places');
      equal(now.slice(0, 3).map((o) => o.stitch), [0, 1, 2].map(() => was[0].stitch), 'the stitches');
    },
  },
  'edit.transformAgain': {
    on: [0, 1],
    async prep(app) {
      const { objects } = await design(app);
      const [x, y] = middle(objects[0]);
      await dragAt(app, [x, y], [x + 9, y + 4]);
      await until('the move', async () => !same((await design(app)).objects, objects), 4000);
      app.first = objects[0];
    },
    check(now, was, { app }) {
      const [a, b, c] = [app.first, was[0], now[0]].map(middle);
      ok(Math.hypot(b[0] - a[0], b[1] - a[1]) > 5, 'the finger moved it');
      near([c[0] - b[0], c[1] - b[1]], [b[0] - a[0], b[1] - a[1]], 'the same move again');
      equal(now.slice(2), was.slice(2), 'the other objects');
    },
  },
  'edit.resetRotationCentre': {
    on: [0],
    still: true,
    async prep(app) {
      const mark = async (sel) => { const b = await app.box(`.k-canvas-overlay ${sel}`); return [b.x + b.w / 2, b.y + b.h / 2]; };
      await app.tap(...(await mark('.k-rotate-handle')));
      await until('the rotation centre', () => app.ev(`!!document.querySelector('.k-pivot')`));
      const [x, y] = await mark('.k-pivot-ring');
      app.centre = [x, y];
      await app.drag(x, y, x + 60, y + 50);
      await until('the moved centre', () => app.ev(`!!document.querySelector('.k-pivot.moved')`));
    },
    check: (now, was, { app }) => until('the centre in the middle', async () => {
      const b = await app.box('.k-canvas-overlay .k-pivot-ring');
      return !b || Math.hypot(b.x + b.w / 2 - app.centre[0], b.y + b.h / 2 - app.centre[1]) < 2;
    }, 3000),
  },
};

// ---------------------------------------------------------------- shapes over each other

/** Two rectangles over each other, a frame (a rectangle with a hole) and a wavy line. */
async function overlapping(app) {
  await intoEditor(app);
  await shape(app, 'tool.rect', 12, -31, 38, -11);
  await shape(app, 'tool.rect', 18, -26, 32, -16);
  await select(app, [0, 1]);
  ok(await command(app, 'shape.combine'), 'the frame');
  await shape(app, 'tool.rect', -36, -31, -8, -12);
  await shape(app, 'tool.rect', -20, -22, 6, 0);
  await thread(app, 3);
  const wave = Array.from({ length: 41 }, (_, i) => [-34 + i * 1.7, 14 + 4 * Math.sin(i / 3)]);
  if (app.kind === 'ios') await points(app, 'tool.line', ...wave.filter((_, i) => i % 4 === 0)); // Apple's test finger can only move straight
  else {
    ok(await command(app, 'tool.freehand'), 'the freehand line');
    const way = await Promise.all(wave.map((p) => pixels(app, p)));
    await app.touch('touchStart', [{ x: way[0][0], y: way[0][1] }]);
    for (const [x, y] of way.slice(1)) { await app.touch('touchMove', [{ x, y }]); await sleep(20); }
    await app.touch('touchEnd', []);
  }
  await until('the wavy line', async () => (await design(app)).objects.length === 4);
  ok(await command(app, 'tool.select'), 'back to selecting');
  const { objects } = await design(app);
  equal(objects.map((o) => outlines(o).length), [2, 1, 1, 1], 'outlines of the shapes');
}
const [FRAME, UNDER, OVER, WAVE] = ALL;
/** The part the two rectangles share. */
const shared = (was) => { const [a, b] = [box(was[UNDER]), box(was[OVER])]; return [b[0], b[1], a[2], a[3]]; };
const size = ([l, t, r, b]) => (r - l) * (b - t);
const grown = ([l, t, r, b], d) => [l - d, t - d, r + d, b + d];
const nodes = (o) => o.shape.path.subpaths.flatMap((p) => p.nodes);
const others = (now, was, changed) => equal(now.filter((o) => !changed.includes(o.id)), was.filter((o) => !changed.includes(o.id)), 'the other objects');
/** The table entry of closing the wavy line. */
const closes = (more) => ({
  on: [WAVE],
  async check(now, was, { app }) {
    await told(app, /^Path closed/);
    equal([was, now].map((l) => l[WAVE].shape.path.subpaths[0].closed), [false, true], 'closed before and after');
    near(outlines(now[WAVE]), outlines(was[WAVE]), 'its points');
    others(now, was, [was[WAVE].id]);
    more(nodes(now[WAVE]));
  },
});

const SHAPES = {
  'shape.weld': {
    on: [UNDER, OVER],
    check(now, was) {
      equal(ids(now), ids(was).filter((id) => id !== was[UNDER].id), 'the top shape stays, the other is gone');
      const [a, b] = [box(was[UNDER]), box(was[OVER])];
      near(box(now[1]), [a[0], a[1], b[2], b[3]], 'around both');
      near(area(outlines(now[1])[0]), size(a) + size(b) - size(shared(was)), 'its area', 1);
      equal([outlines(now[1]).length, outlines(now[1])[0].length, now[1].thread, now[1].stitch], [1, 8, was[OVER].thread, was[OVER].stitch], 'outlines, points, thread and stitch');
    },
  },
  'shape.intersect': {
    on: [UNDER, OVER],
    check(now, was) {
      equal(ids(now), ids(was).filter((id) => id !== was[UNDER].id), 'the top shape stays, the other is gone');
      near(box(now[1]), shared(was), 'the shared part');
      near(area(outlines(now[1])[0]), size(shared(was)), 'its area', 1);
    },
  },
  'shape.subtract': {
    on: [UNDER, OVER],
    check(now, was) {
      equal(ids(now), ids(was), 'the objects');
      others(now, was, [was[UNDER].id]);
      near(box(now[UNDER]), box(was[UNDER]), 'the lower one keeps its outside');
      near(area(outlines(now[UNDER])[0]), size(box(was[UNDER])) - size(shared(was)), 'and loses the shared part', 1);
    },
  },
  'shape.subtractBack': {
    on: [UNDER, OVER],
    check(now, was) {
      equal(ids(now), ids(was), 'the objects');
      others(now, was, [was[OVER].id]);
      near(area(outlines(now[OVER])[0]), size(box(was[OVER])) - size(shared(was)), 'the top one loses the shared part', 1);
    },
  },
  'shape.divide': {
    on: [UNDER, OVER],
    async then(app) { await panel(app, /^Divide overlaps$/); await number(app, 'Overlap', 0); await inPanel(app, /^Apply$/); },
    check(now, was) {
      equal(ids(now), ids(was), 'the objects');
      near([UNDER, OVER].map((i) => area(outlines(now[i])[0])), [size(box(was[UNDER])) - size(shared(was)), size(box(was[OVER]))], 'the two areas lie side by side', 1);
    },
  },
  'shape.combine': {
    on: [UNDER, OVER],
    check(now, was) {
      equal(ids(now), ids(was).filter((id) => id !== was[UNDER].id), 'one object of the two');
      near(outlines(now[1]), [outlines(was[UNDER])[0], outlines(was[OVER])[0]], 'both outlines');
    },
  },
  'shape.removeHoles': {
    on: [FRAME],
    check(now, was) { near(outlines(now[FRAME]), [outlines(was[FRAME])[0]], 'the outside only'); others(now, was, [was[FRAME].id]); },
  },
  'shape.fillHoles': {
    on: [FRAME],
    async then(app) { await panel(app, /^Fill holes$/); await inPanel(app, /^Exact$/); await inPanel(app, /^Apply$/); },
    check(now, was) {
      equal([now.length, now[1].stitch.type, now[1].thread], [5, 'fill', was[FRAME].thread], 'objects, stitch and thread of the new one');
      near(outlines(now[1]), [outlines(was[FRAME])[1]], 'it is as large as the hole');
      others(now, was, [now[1].id]);
    },
  },
  'shape.outline': {
    on: [OVER],
    async then(app) { await panel(app, /^Outline/); await number(app, 'Distance', 3); await inPanel(app, /^Satin line$/); await inPanel(app, /^Apply$/); },
    check(now, was) {
      const line = now[OVER + 1];
      equal([now.length, line.stitch.type, line.stitch.centre_line, line.thread === was[OVER].thread], [5, 'satin', true, false], 'objects; stitch, along the line, thread of the shape');
      near(box(line), grown(box(was[OVER]), 3), 'three millimetres outside');
      others(now, was, [line.id]);
    },
  },
  'shape.simplify': {
    on: [WAVE],
    async then(app) {
      await panel(app, /^Simplify$/);
      await number(app, 'Tolerance', 1);
      await sleep(400);
      app.told = (await app.text('.k-arr-fn-note')).match(/\d+/g).map(Number);
      await inPanel(app, /^Apply$/);
    },
    check(now, was, { app }) {
      const counts = [was, now].map((l) => nodes(l[WAVE]).length);
      ok(counts[1] < counts[0] && counts[1] >= 2, `fewer points: ${counts}`);
      equal(app.told, counts, 'the points the panel told');
      near([0, -1].map((i) => outlines(now[WAVE])[0].at(i)), [0, -1].map((i) => outlines(was[WAVE])[0].at(i)), 'its ends');
    },
  },
  'shape.closeStraight': closes((points) => ok(!points[0].h_in && !points.at(-1).h_out, 'the new side is straight')),
  'shape.closeSmooth': closes((points) => ok(points[0].h_in && points.at(-1).h_out, 'the new side is a curve')),
  'shape.knockdown': {
    on: [],
    check(now, was) {
      equal(now.slice(1), was, 'the other objects');
      equal([now[0].stitch.type, now[0].stitch.pattern], ['open_fill', 'grid'], 'its stitch');
      const all = was.map(box);
      near(box(now[0]), grown([0, 1, 2, 3].map((i) => (i < 2 ? Math.min : Math.max)(...all.map((b) => b[i]))), 2), 'two millimetres around everything', 0.5);
    },
  },
  'shape.roundCorners': {
    on: [UNDER],
    async then(app) { await panel(app, /^Round corners$/); await number(app, 'Radius', 4); await inPanel(app, /^Chamfer$/); await inPanel(app, /^Apply$/); },
    check(now, was) {
      equal(nodes(now[UNDER]).length, 8, 'its points');
      near(area(outlines(now[UNDER])[0]), size(box(was[UNDER])) - 4 * 8, 'its area without the corners', 0.5);
      others(now, was, [was[UNDER].id]);
    },
  },
  'edit.addBorder': {
    on: [OVER],
    check(now, was) {
      const line = now[OVER + 1];
      equal([now.length, line.stitch.type, line.stitch.centre_line, line.thread === was[OVER].thread], [5, 'satin', true, false], 'objects; stitch, along the line, thread of the shape');
      near(outlines(line), outlines(was[OVER]), 'on the outline of the shape');
      others(now, was, [line.id]);
    },
  },
};

// ---------------------------------------------------------------- copies that follow, branches

/** A small rectangle to copy and three lines that cross. */
async function patternAndLines(app) {
  await intoEditor(app);
  await shape(app, 'tool.rect', -30, -31, -18, -23);
  await points(app, 'tool.line', [-30, 8], [22, 8]);
  await points(app, 'tool.line', [-12, -2], [-12, 20]);
  await points(app, 'tool.line', [10, -2], [10, 20]);
  ok(await command(app, 'tool.select'), 'back to selecting');
}
const LINES = [1, 2, 3];
const mirrored = async (app) => { ok(await command(app, 'arrange.mirrorSymmetry'), 'a mirrored copy'); await until('the copy', async () => (await design(app)).objects.length === 5); };
const branched = async (app) => { ok(await command(app, 'arrange.branch'), 'a unit'); await until('the unit', async () => (await design(app)).branches?.length === 1); };
/** The copies stand behind their original, are as large as it and lie at these places. */
function copies(now, was, places) {
  const n = places.length;
  equal([now[0], now.slice(n + 1)], [was[0], was.slice(1)], 'the original and the other objects');
  near(now.slice(1, n + 1).map(middle).sort((a, b) => a[0] - b[0] || a[1] - b[1]), places.sort((a, b) => a[0] - b[0] || a[1] - b[1]), 'the places of the copies', 0.2);
  near(now.slice(1, n + 1).map((o) => area(outlines(o)[0])), places.map(() => size(box(was[0]))), 'the areas of the copies', 0.5);
}
const COPIES = {
  'arrange.mirrorSymmetry': {
    on: [0],
    steps: 3,
    async then(app) {
      await panel(app, /^Linked copies$/);
      await inPanel(app, /^Both$/);
      await until('three copies', async () => (await design(app)).objects.length === 7);
      await number(app, 'Axis Y', -5);
    },
    check(now, was) { const [x, y] = middle(was[0]); copies(now, was, [[-x, y], [x, -10 - y], [-x, -10 - y]]); },
  },
  'arrange.wreath': {
    on: [0],
    steps: 2,
    async then(app) { await panel(app, /^Linked copies$/); await number(app, 'Copies in the circle', 4); },
    check(now, was) { const [x, y] = middle(was[0]); copies(now, was, [[-y, x], [-x, -y], [y, -x]]); },
  },
  'arrange.array': {
    on: [0],
    steps: 2,
    async then(app) { await panel(app, /^Linked copies$/); await number(app, 'Columns', 3); },
    check(now, was, d) {
      const [x, y] = middle(was[0]);
      const { dx, dy } = d.now.links[0].kind;
      ok(dx > width(was[0]) && dy > height(was[0]), `room between the copies: ${dx}, ${dy}`);
      copies(now, was, [[1, 0], [2, 0], [0, 1], [1, 1], [2, 1]].map(([i, k]) => [x + i * dx, y + k * dy]));
    },
  },
  'arrange.selectLinked': { ...selects([0], [0, 1]), prep: mirrored },
  'arrange.unlink': {
    on: [0],
    prep: mirrored,
    check: (now, was, d) => { equal(now, was, 'the objects'); equal([d.was.links.length, d.now.links?.length ?? 0], [1, 0], 'links before and after'); },
  },
  'arrange.removeDecoration': {
    on: [0],
    prep: mirrored,
    async check(now, was, d) {
      equal(now, was.filter((o, i) => i !== 1), 'everything but the copy');
      equal(d.now.links?.length ?? 0, 0, 'links');
      await told(d.app, /^Decoration removed/);
    },
  },
  'arrange.branch': {
    on: LINES,
    async check(now, was, d) {
      equal(now, was, 'the objects');
      equal(d.now.branches.map((b) => [b.members, !!b.redwork]), [[ids(was.slice(1)), false]], 'the unit');
      await told(d.app, /^3 objects are sewn as one unit/);
    },
  },
  'arrange.redwork': {
    on: LINES,
    async check(now, was, d) {
      equal(d.now.branches.map((b) => [b.members, !!b.redwork]), [[ids(was.slice(1)), true]], 'the route');
      await told(d.app, /^Redwork route made: it ends where it started/);
    },
  },
  'arrange.unbranch': {
    on: LINES,
    prep: branched,
    check: (now, was, d) => { equal(now, was, 'the objects'); equal(d.now.branches?.length ?? 0, 0, 'units'); },
  },
};

// ---------------------------------------------------------------- stitch settings

/** Two fills, the upper one (its rows further apart) over most of the lower one, a satin line with a corner, a line. */
async function sewn(app) {
  await intoEditor(app);
  await shape(app, 'tool.rect', -36, -31, -8, -9);
  await shape(app, 'tool.rect', -28, -33, 10, 2);
  await properties(app, true);
  await number(app, 'Density (row spacing)', 0.6, '.k-properties');
  await properties(app, false);
  await points(app, 'tool.satin', [18, -28], [18, -8], [36, -8]);
  await points(app, 'tool.line', [-34, 12], [0, 8], [30, 16]);
  ok(await command(app, 'tool.select'), 'back to selecting');
  equal((await design(app)).objects.map((o) => [o.stitch.type, o.stitch.spacing]), [['fill', 0.4], ['fill', 0.6], ['satin', 0.4], ['run', undefined]], 'the stitches');
}
/** The table entry of what the thread does after the selected objects. */
const connects = (kind, prep) => ({
  on: [0, 1],
  prep,
  check(now, was) { equal(now.map((o) => o.connector ?? 'auto'), [kind, kind, 'auto', 'auto'], 'after each object'); equal(now.map(({ connector, ...o }) => o), was.map(({ connector, ...o }) => o), 'all else'); },
});
/** The table entry of a switch of the selected fill that is on for new designs. */
const switchesOff = (key) => ({
  on: [0],
  async prep(app) { app.before = await stitches(app); },
  async check(now, was, { app }) {
    equal(now, was.map((o, i) => (i ? o : { ...o, [key]: false })), 'the objects');
    await until('more stitches', async () => (await stitches(app)) > app.before, 5000);
  },
});
const STITCHES = {
  'edit.copySettings': { on: [1], still: true, check: (now, was, { app }) => told(app, /^Stitch settings copied \(Fill/) },
  // what the command before this one copied
  'edit.pasteSettings': {
    on: [0],
    check(now, was) { equal([now[0].stitch, now[0].underlay], [was[1].stitch, was[1].underlay], 'stitch and underlay'); others(now, was, [was[0].id]); },
  },
  'edit.useAsDefault': {
    on: [1],
    still: true,
    async check(now, was, d) {
      await until('a message', () => d.app.has(/./, '.k-toast'), 4000);
      const next = await shape(d.app, 'tool.rect', 18, 0, 36, 7);
      equal(next.stitch, was[1].stitch, 'the stitch of the next fill');
      await back(d.app, d.was);
    },
  },
  'edit.connector.trim': connects('trim'),
  'edit.connector.travel': connects('travel'),
  'edit.connector.stop': connects('stop'),
  'edit.connector.auto': connects('auto', async (app) => { ok(await command(app, 'edit.connector.trim'), 'a trim first'); await until('the trims', async () => (await design(app)).objects[1].connector === 'trim'); }),
  'edit.removeHiddenStitching': switchesOff('remove_overlaps'),
  'edit.skipHiddenEdgeRun': switchesOff('skip_hidden_edge_run'),
  'edit.reverseDirection': {
    on: [3],
    check(now, was) { near(outlines(now[3])[0], outlines(was[3])[0].toReversed(), 'the points'); others(now, was, [was[3].id]); },
  },
  'edit.reverseDirection of an area': {
    on: [0],
    check(now, was) {
      ok(!was[0].entry && now[0].entry && now[0].exit, 'a start and an end are set');
      others(now, was, [was[0].id]);
    },
  },
  'edit.clearAngleLines': {
    on: [0],
    async prep(app) {
      ok(await command(app, 'tool.angleLines'), 'the tool');
      await dragAt(app, [-34, -28], [-30, -12]);
      await until('the angle line', async () => (await design(app)).objects[0].angle_lines?.length === 1);
      ok(await command(app, 'tool.select'), 'back to selecting');
    },
    check(now, was) { equal(now[0].angle_lines?.length ?? 0, 0, 'angle lines'); others(now, was, [was[0].id]); },
  },
  'shape.breakColumns': {
    on: [2],
    check(now, was) {
      const parts = now.filter((o) => !was.some((w) => w.id === o.id && same(w, o)));
      ok(parts.length >= 1 && parts.every((o) => o.shape.type === 'column' && o.stitch.type === 'satin'), `satin columns: ${parts.map((o) => o.shape.type)}`);
      const [l, t] = box(was[2]);
      near(box(parts[0]).slice(0, 2), [l - was[2].stitch.width / 2, t], 'where the line was', 0.2);
      equal(now.filter((o) => !parts.includes(o)), was.filter((o, i) => i !== 2), 'the other objects');
    },
  },
};
const FILLS = {
  'edit.radialFill': {
    on: [1],
    check(now, was) { const { x, y } = now[1].stitch.radial_centre; near(world(now[1], { x, y }), middle(was[1]), 'the centre', 0.3); others(now, was, [was[1].id]); },
  },
  'edit.stampSelection': {
    on: [0, 1],
    check(now, was) {
      equal([ids(now), now[0].stitch.stamps?.length], [ids(was.slice(1)), 1], 'the objects, and the stamps of the fill');
      equal(now.slice(1), was.slice(2), 'the other objects');
    },
  },
  'edit.blendColours': {
    on: [1],
    async check(now, was, { app }) {
      equal([now.length, now[2].stitch.type, now[2].thread === was[1].thread], [5, 'fill', false], 'objects; stitch and thread of the second layer');
      ok(now[1].stitch.density_profile && now[2].stitch.density_profile, 'both fade');
      near(outlines(now[2]), outlines(was[1]), 'the outline of the second layer');
      await told(app, /^Blend made/);
    },
  },
  'edit.laceMode': {
    on: [],
    async check(now, was, d) { equal([!!d.was.settings.lace, !!d.now.settings.lace, now], [false, true, was], 'lace before and after, the objects'); await told(d.app, /^New fills are now a lace lattice/); },
  },
  'edit.saveStyle': {
    on: [1],
    still: true,
    async then(app) {
      await panel(app, /^Stitch styles$/);
      await app.press(/./, '.k-decor-style-name input');
      await app.key('a', { ctrl: true });
      await app.type('My rows');
      await app.press(/^Save$/, '.k-decor-style-name button');
    },
    check: (now, was, { app }) => told(app, /^Style “My rows” saved in your styles/),
  },
  // the style of the command before this one
  'edit.styles': {
    on: [0],
    async then(app) {
      await panel(app, /^Stitch styles$/);
      await app.press(/./, '.k-decor-style-filter');
      await app.type('My rows');
      await app.press(/^Apply$/, '.k-decor-style-row button');
    },
    check(now, was) { equal([now[0].stitch, now[0].underlay], [was[1].stitch, was[1].underlay], 'stitch and underlay'); others(now, was, [was[0].id]); },
  },
};

// ---------------------------------------------------------------- threads

/** Three rectangles in the threads 1, 3 and 1, for a machine with several needles. */
async function striped(app) {
  await intoEditor(app);
  await properties(app, true);
  await app.press(/^Machine/, '.k-machine-trigger');
  await app.press(/needles/, '.k-machine-popover .k-option');
  await properties(app, false);
  await shape(app, 'tool.rect', -36, -30, -16, -14);
  await shape(app, 'tool.rect', -9, -30, 11, -14);
  await thread(app, 3);
  await shape(app, 'tool.rect', 18, -30, 38, -14);
  await thread(app, 1);
  equal((await design(app)).objects.map((o) => o.thread), [0, 2, 0], 'the threads of the shapes');
}
const colours = (d) => d.objects.map((o) => d.palette[o.thread].color);
const THREADS = {
  'edit.autoSequence': {
    on: [],
    check(now, was) {
      equal(ids(now).sort(), ids(was).sort(), 'the objects');
      equal(now.filter((o, i) => i && o.thread !== now[i - 1].thread).length, 1, 'colour changes');
    },
  },
  'edit.splitThread': {
    on: [0],
    check(now, was, d) {
      equal([d.now.palette.length, now.map((o) => o.thread)], [d.was.palette.length + 1, [1, 3, 0]], 'the palette, and the threads of the objects');
      equal(colours(d.now), colours(d.was), 'the colours of the objects');
    },
  },
  'edit.shuffleColours': {
    on: [],
    check(now, was, d) {
      equal(now, was, 'the objects');
      equal(d.now.palette, d.was.palette.map((t, i) => d.was.palette[{ 0: 2, 2: 0 }[i] ?? i]), 'the two used colours change places');
    },
  },
  'edit.removeUnusedThreads': {
    on: [],
    async check(now, was, d) {
      equal([d.now.palette, now.map((o) => o.thread)], [[d.was.palette[0], d.was.palette[2]], [0, 1, 0]], 'the palette, and the threads of the objects');
      await told(d.app, /^Removed \d+ unused threads/);
    },
  },
  'edit.needleMap': {
    on: [],
    async then(app, was) {
      await until('the window', () => app.has(/^Needle map$/, '.k-modal-title'));
      await app.choose(`.k-modal select[aria-label="Needle for ${was.palette[2].name}"]`, /^Needle 5$/);
      await app.press(/^Apply$/, '.k-modal-footer button');
    },
    check: (now, was, d) => equal([now, d.now.settings.needles[2]], [was, 5], 'the objects, and the needle of the second colour'),
  },
  'edit.convertCharts': {
    on: [],
    async then(app) {
      await until('the window', () => app.has(/^Thread charts$/, '.k-modal-title'));
      const last = await app.ev(`[...document.querySelector('#k-convert-to').options].map((o) => o.text).at(-1)`);
      await app.choose('#k-convert-to', new RegExp(last.replace(/\W/g, '.')));
      await app.press(/^Replace the threads$/, '.k-modal button');
      await app.press(/^Close/, '.k-modal-close');
    },
    check(now, was, d) {
      equal(now, was, 'the objects');
      ok([0, 2].every((i) => !same(d.now.palette[i], d.was.palette[i])), 'the used threads come from the chart');
      equal(d.now.palette[1], d.was.palette[1], 'a thread that is not used');
      ok(d.now.settings.thread_chart !== d.was.settings.thread_chart, `the chart ${d.now.settings.thread_chart}`);
    },
  },
  'edit.addToStash': {
    on: [],
    still: true,
    async check(now, was, { app }) {
      await told(app, /^2 threads added to My stash/);
      ok(await command(app, 'edit.threadCharts'), 'the charts');
      await until('the two threads in the stash', async () => /My stash.*2 threads/s.test(await app.text('.k-modal-body')), 4000);
      await app.press(/^Close/, '.k-modal-close');
    },
  },
};

// ---------------------------------------------------------------- frames, monograms, my elements

const ELEMENTS = {
  'arrange.addFrame': {
    on: [0],
    async then(app) {
      await panel(app, /^Add frame$/);
      await app.press(/^Circle/, '.k-el-frames [role=radio]');
      await number(app, 'Gap', 4);
      await inPanel(app, /^Running$/);
      await inPanel(app, /^Add frame$/);
    },
    check(now, was) {
      equal([now.length, now.at(-1).stitch.type, now.slice(0, -1)], [2, 'run', was], 'objects, the stitch of the frame, the framed one');
      const [x, y] = middle(was[0]);
      near(middle(now[1]), [x, y], 'the middle of the frame', 0.3);
      near(width(now[1]) / 2, Math.hypot(width(was[0]), height(was[0])) / 2 + 4, 'the circle passes the corners at 4 mm', 0.6);
    },
  },
  'arrange.monogram': {
    on: [],
    async then(app) {
      await panel(app, /^Monogram$/);
      await inPanel(app, /^Classic three letters$/);
      await app.press(/./, '#k-el-initials');
      await app.key('a', { ctrl: true });
      await app.type('KLM');
      await app.choose('#k-el-frame', /^Circle/);
      await inPanel(app, /^Add monogram$/);
    },
    check(now, was, d) {
      equal(now.slice(0, 1), was, 'the shape');
      const added = now.slice(1);
      equal(added.filter((o) => o.shape.type === 'text').map((o) => o.shape.text).join('').split('').sort().join(''), 'KLM', 'the letters');
      ok(added.some((o) => o.shape.type !== 'text'), 'the frame');
      equal(d.now.groups.map((g) => [g.name, g.members.length]), [['Monogram KLM', added.length]], 'the group');
    },
  },
  'arrange.saveElement': {
    on: [0],
    async then(app) {
      await panel(app, /^Save as element$/);
      await app.press(/./, '#k-el-name');
      await app.key('a', { ctrl: true });
      await app.type('Patch');
      await inPanel(app, /^Save$/);
      await told(app, /^“Patch” saved to My elements/);
      await app.press(/^Patch/, '.k-el-tile, .k-elements button');
    },
    check(now, was) {
      equal([now.length, now[0], now[1]?.stitch], [2, was[0], was[0].stitch], 'objects, the first one, the stitch of the inserted one');
      near([width(now[1]), height(now[1])], [width(was[0]), height(was[0])], 'its size');
    },
  },
};

// ---------------------------------------------------------------- hoops

/** A design longer than the hoop. */
async function tall(app) {
  await intoEditor(app);
  const [x, y] = await pixels(app, [0, -5]);
  await app.pinch(x, y, 100, 65);
  await shape(app, 'tool.rect', -14, -80, 14, 80);
}
const hoopings = async (app) => (await design(app)).hoopings?.length ?? 0;
const HOOPS = {
  'arrange.hooping': {
    async then(app) {
      await panel(app, /^Hooping$/);
      await inPanel(app, /^Add$/);
      await until('a hooping', async () => (await hoopings(app)) === 1);
      await inPanel(app, /^Done$/);
      await until('the end of the mode', async () => !(await app.has(/^Hooping$/, '.k-fn-title')));
    },
    check: (now, was, d) => equal([now, d.now.hoopings.length], [was, 1], 'the objects and the hoopings'),
  },
  'arrange.hoopingSplit': {
    async then(app) {
      await panel(app, /^Hooping$/);
      await until('the split', async () => /Every stitch is in a hooping/.test(await app.text('.k-hooping-status')), 8000);
      await inPanel(app, /^Done$/);
    },
    check(now, was, d) {
      equal([now, d.now.hoopings.length], [was, 2], 'the objects and the hoopings');
      const [a, b] = d.now.hoopings.map((h) => h.center.y);
      ok(Math.abs(a - b) > 50 && Math.abs(a - b) < 100, `one above the other, over each other a little: ${a}, ${b}`);
    },
  },
  'arrange.hoopingRepeat': {
    async then(app) {
      await panel(app, /^Hooping$/);
      await number(app, 'Hoopings', 3);
      await inPanel(app, /^(Down|↓)$/);
      await inPanel(app, /^Use 3 hoopings$/);
      await until('the hoopings', async () => (await hoopings(app)) === 3);
      await inPanel(app, /^Done$/);
    },
    check(now, was, d) {
      equal(now, was, 'the objects');
      const c = d.now.hoopings.map((h) => h.center);
      near(c.map((p) => p.x), c.map(() => c[0].x), 'in one column');
      near(c[2].y - c[1].y, c[1].y - c[0].y, 'equal steps');
      ok(c[1].y - c[0].y > 50, 'downwards');
    },
  },
  'arrange.rotateToFit': {
    async prep(app) {
      await none(app);
      await properties(app, true);
      await app.choose('select[aria-label="Hoop"]', /240 × 150/);
      await properties(app, false);
    },
    check(now, was) {
      near([width(now[0]), height(now[0])], [height(was[0]), width(was[0])], 'width and height');
      near(middle(now[0]), [0, 0], 'the middle', 0.2);
    },
  },
};

// ---------------------------------------------------------------- cut, copy, paste, points and holes

/** One object moved by (d, d) and nothing else about it changed. */
const shifted = (o, was, d) => { near(outlines(o), outlines(was).map((l) => l.map(([x, y]) => [x + d, y + d])), 'its place'); equal([o.stitch, o.thread], [was.stitch, was.thread], 'stitch and thread'); };
const PASTE = {
  'edit.cut': { on: [0], check: (now, was) => equal(now, was.slice(1), 'the objects that stay') },
  // the shape that the command before this one took away
  'edit.paste': { on: [1], check(now, was) { equal([now.length, now.slice(0, 2)], [3, was], 'objects, those from before'); shifted(now[2], was[0], 2); } },
  'edit.copy': {
    on: [1],
    still: true,
    async check(now, was, { app }) {
      ok(await command(app, 'edit.pasteInPlace'), 'it can be pasted');
      const [, , o] = await until('the pasted shape', async () => { const { objects } = await design(app); return objects.length === 3 && objects; });
      shifted(o, was[1], 0);
      await app.press(/^Undo/);
      await until('the step back', async () => (await design(app)).objects.length === 2);
    },
  },
  'edit.pasteInPlace': { on: [0], check(now, was) { equal([now.length, now[0], now[2]], [3, was[0], was[1]], 'objects: the new one follows the selected one'); shifted(now[1], was[1], 0); } },
  'edit.addHole': {
    on: [0],
    async then(app, { objects }) {
      const [l, t, r, b] = box(objects[0]);
      app.hole = [[l + 6, t + 6], [r - 6, t + 6], [r - 6, b - 6], [l + 6, b - 6]];
      for (const p of [...app.hole, app.hole[0]]) await tapAt(app, p);
    },
    async check(now, was, { app }) {
      near(outlines(now[0])[0], outlines(was[0])[0], 'the outside');
      near(outlines(now[0])[1], app.hole, 'the hole', 1.5);
      others(now, was, [was[0].id]);
      ok(await command(app, 'tool.select'), 'back to selecting');
    },
  },
  'edit.reshape': {
    on: [0],
    async then(app, { objects }) {
      const [, , r, b] = box(objects[0]);
      await dragAt(app, [r, b], [r - 9, b - 7]);
    },
    async check(now, was, { app }) {
      const [, , r, b] = box(was[0]);
      const corner = (o) => outlines(o)[0].findIndex(([x, y]) => x > r - 12 && y > b - 12);
      near(outlines(now[0])[0][corner(was[0])], [r - 9, b - 7], 'the corner under the finger', 1.5);
      equal(nodes(now[0]).filter((n, i) => i !== corner(was[0])), nodes(was[0]).filter((n, i) => i !== corner(was[0])), 'the other corners');
      ok(await command(app, 'tool.select'), 'back to selecting');
    },
  },
};

// ---------------------------------------------------------------- text

/** The text "Ada", selected, with the sheets of a phone closed. */
async function ada(app) {
  await intoEditor(app);
  await addText(app, 'Ada');
  await app.press(/^Done$/);
  await properties(app, false);
}
const textBack = async (app) => { if (!(await app.ev(`!!document.querySelector('.k-canvas-overlay .k-bbox')`))) await tapAt(app, [0, 0]); };
const TEXT = {
  'edit.chooseFont': {
    prep: textBack,
    async then(app) {
      await until('the list of fonts', () => app.has(/./, '.k-lt-font-popover [role=option]'));
      await app.press(/./, '.k-lt-font-search');
      await app.type('Brush');
      await app.press(/^Kasnak Brush/, '.k-lt-font-popover [role=option]');
    },
    async check([now], [was], { app }) {
      equal([now.shape.text, now.shape.font.name], ['Ada', 'kasnak-brush'], 'text and font');
      ok(!same(now.shape.font, was.shape.font), 'another font than before');
      await properties(app, false);
    },
  },
  'edit.insertSymbol': {
    prep: textBack,
    async then(app) {
      await app.press(/^Symbols$/, '.k-lt-chars [role=radio]');
      await app.press(/^Insert €$/, '.k-lt-char');
    },
    async check([now], was, { app }) {
      ok(/^(€Ada|Ada€)$/.test(now.shape.text), `the text: ${now.shape.text}`);
      await app.key('Escape');
      await properties(app, false);
    },
  },
  'edit.toggleGuide': {
    prep: textBack,
    by: 'Make guide', // its name in the list goes with the text it is for
    async check([now], [was], { app }) {
      equal(now, { ...was, guide: true }, 'the text');
      await until('no stitches', async () => (await stitches(app)) === 0, 5000);
    },
  },
  'edit.resetLetters': {
    async prep(app) {
      await textBack(app);
      ok(await command(app, 'edit.adjustLetters'), 'the letters');
      const r = await until('the handle of a letter', () => app.box('.k-canvas-overlay .k-letter-handle'));
      await app.drag(r.x + r.w / 2, r.y + r.h / 2, r.x + r.w / 2, r.y + r.h / 2 - 25);
      await until('the moved letter', async () => (await design(app)).objects[0].shape.glyph_overrides?.length === 1);
      await app.press(/^Done$/, '.k-tool-options button');
    },
    check: ([now]) => equal(now.shape.glyph_overrides?.length ?? 0, 0, 'moved letters'),
  },
  'edit.textToObjects': {
    async prep(app) { await textBack(app); app.before = await stitches(app); },
    async check(now, [was], { app }) {
      ok(now.length >= 3 && now.every((o) => o.shape.type !== 'text' && o.thread === was.thread), `an object or more for each letter: ${now.map((o) => o.name)}`);
      ok(box(now[0])[2] < box(now.at(-1))[0], 'the first letter is left of the last one');
      await told(app, new RegExp(`^Converted to ${now.length} objects`));
      ok(Math.abs((await stitches(app)) / app.before - 1) < 0.1, `it sews about the same: ${app.before} → ${await stitches(app)} stitches`);
    },
  },
};

// ---------------------------------------------------------------- only in the apps

/** Two appliqués, the second over a corner of the first, and a line. */
async function appliques(app) {
  await intoEditor(app);
  for (const corners of [[-34, -32, -4, -12], [-14, -22, 18, -2]]) {
    await shape(app, 'tool.rect', ...corners);
    ok(await command(app, 'tool.applique'), 'the appliqué tool');
    await app.press(/^Make the selected shape an appliqué$/, '.k-tool-options button');
    await until('the appliqué', async () => (await design(app)).objects.at(-1).stitch.type === 'applique');
  }
  await points(app, 'tool.line', [-20, 8], [0, 18], [20, 8]);
  ok(await command(app, 'tool.select'), 'back to selecting');
}
/** The table entry of making a motif of the line: `drawing` = its points in the units of a motif, 1 = the width of the line. */
const makes = (kind, message, drawing) => ({
  on: [2],
  async check(now, was, d) {
    equal([now, d.now.motifs.map((m) => m.kind)], [was, [kind]], 'the objects and what was made');
    near(d.now.motifs[0].path.subpaths[0].nodes.map(({ p }) => [p.x, p.y]), drawing, 'its drawing', 0.02);
    await told(d.app, message);
  },
});
const APPS = {
  'edit.makeMotif': makes('motif', /^Motif “.*” made/, [[0, -0.125], [0.5, 0.125], [1, -0.125]]),
  'edit.makePattern': makes('pattern', /^Fill pattern “.*” made/, [[0, 0], [0.5, 0.25], [1, 0]]),
  'edit.batchApplique': {
    on: [0, 1],
    check(now, was, d) {
      equal(d.now.branches?.map((b) => b.members), [ids(was.slice(0, 2))], 'they are sewn as one unit');
      ok(nodes(now[0]).length > nodes(was[0]).length, 'the lower one is cut where the upper one lies on it');
      equal(now.slice(1), was.slice(1), 'the other objects');
    },
  },
};

export default [
  {
    name: 'align, spread and size four shapes',
    upright: true,
    async run(app) {
      await four(app);
      await each(app, PLACES);
    },
  },
  {
    name: 'sewing order and groups',
    upright: true,
    async run(app) {
      await four(app);
      await each(app, { ...ORDER, ...GROUPS });
    },
  },
  {
    name: 'select, hide and move again',
    upright: true,
    async run(app) {
      await four(app);
      await each(app, { ...CHOOSING, ...MOVES });
    },
  },
  {
    name: 'join, cut and change shapes',
    upright: true,
    async run(app) {
      await overlapping(app);
      await each(app, SHAPES);
    },
  },
  {
    name: 'copies that follow, branches and redwork',
    upright: true,
    async run(app) {
      await patternAndLines(app);
      await each(app, COPIES);
    },
  },
  {
    name: 'stitch settings, connections, direction',
    upright: true,
    async run(app) {
      await sewn(app);
      await each(app, STITCHES);
    },
  },
  {
    name: 'fills, lace and styles',
    upright: true,
    async run(app) {
      await sewn(app);
      await each(app, FILLS);
    },
  },
  {
    name: 'threads, needles and charts',
    upright: true,
    async run(app) {
      await striped(app);
      await each(app, THREADS);
    },
  },
  {
    name: 'frames, monograms and my elements',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await shape(app, 'tool.rect', -16, -26, 14, -6);
      await each(app, ELEMENTS);
    },
  },
  {
    name: 'hoopings and the turned design',
    upright: true,
    async run(app) {
      await tall(app);
      await each(app, HOOPS);
    },
  },
  {
    name: 'undo, redo, cut, copy, paste, holes and points',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await shape(app, 'tool.rect', -36, -30, -8, -6);
      const one = await design(app);
      await shape(app, 'tool.rect', 8, -26, 30, -10);
      const two = await design(app);
      ok(await command(app, 'edit.undo'), 'Undo is switched on');
      equal(await design(app), one, 'the design after Undo');
      ok(await command(app, 'edit.redo'), 'Redo is switched on');
      equal(await design(app), two, 'the design after Redo');
      ok(!(await command(app, 'edit.redo')), 'Redo is switched off when nothing is left');
      await each(app, PASTE);
    },
  },
  {
    name: 'fonts, symbols and letters of a text',
    upright: true,
    async run(app) {
      await ada(app);
      await each(app, TEXT);
    },
  },
  {
    name: 'an older design gets the stitch defaults of today',
    on: ['browser'],
    upright: true,
    async run(app) {
      await intoEditor(app);
      await app.send('Page.setInterceptFileChooserDialog', { enabled: true });
      ok(await command(app, 'file.open'), 'Open');
      const input = await until('the question for a file', async () => (await app.send('Runtime.evaluate', { expression: `document.querySelector('body > input[type=file]')` })).result.objectId);
      await app.send('DOM.setFileInputFiles', { files: [fileURLToPath(new URL('../../../apps/site/design/word.kas', import.meta.url))], objectId: input });
      await until('the design', async () => (await design(app)).objects.length > 0);
      await each(app, {
        'edit.updateDefaults': (now, was, d) => {
          equal([d.was.settings.defaults_version < 10, d.now.settings.defaults_version >= 10, ids(now)], [true, true, ids(was)], 'old before, new after, the objects');
        },
      });
    },
  },
  {
    name: 'an image from the clipboard',
    on: ['browser'],
    upright: true,
    async run(app) {
      await intoEditor(app);
      await app.send('Browser.grantPermissions', { permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'] });
      await app.ev(`(async () => {
        const c = new OffscreenCanvas(40, 20);
        const g = c.getContext('2d');
        g.fillStyle = 'red';
        g.fillRect(0, 0, 40, 20);
        await navigator.clipboard.write([new ClipboardItem({ 'image/png': await c.convertToBlob() })]);
      })()`);
      ok(await command(app, 'edit.pasteImage'), 'Paste image');
      await app.press(/^Use as tracing image/, '.k-modal button');
      const { backdrop } = await until('the image', async () => { const d = await design(app); return d.backdrop && d; });
      near(backdrop.width / backdrop.height, 2, 'width to height');
    },
  },
  {
    name: 'an image from the clipboard that the system does not give',
    on: ['browser'],
    upright: true,
    async run(app) {
      await intoEditor(app);
      await app.send('Browser.setPermission', { permission: { name: 'clipboard-read' }, setting: 'denied' }); // else some systems ask, and nobody answers
      ok(await command(app, 'edit.pasteImage'), 'Paste image');
      await until('a message', () => app.has(/./, '.k-toast'));
      ok(!(await app.has(/Ctrl/, '.k-toast')), 'the message helps a person without a keyboard');
    },
  },
  {
    name: 'the assistant is not offered',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await shape(app, 'tool.rect', -30, -20, 10, 10);
      for (const id of ['view.ai', 'edit.suggestPalette', 'edit.aiImprove']) ok(!(await command(app, id)), `${id} is not in the list`);
    },
  },
  {
    name: 'motifs, patterns and joined appliqués',
    on: ['android', 'ios'],
    upright: true,
    async run(app) {
      await appliques(app);
      await each(app, APPS);
    },
  },
  {
    name: 'a mirror in both directions lays no copy on its original',
    upright: true,
    async run(app) {
      await intoEditor(app);
      const o = await shape(app, 'tool.rect', -36, -30, -20, -18);
      await select(app, [0]);
      ok(await command(app, 'arrange.mirrorSymmetry'), 'a mirrored copy');
      await panel(app, /^Linked copies$/);
      await inPanel(app, /^Both$/);
      const copies = await until('three copies', async () => { const { objects } = await design(app); return objects.length === 4 && objects.slice(1); });
      equal(copies.filter((c) => Math.hypot(middle(c)[0] - middle(o)[0], middle(c)[1] - middle(o)[1]) < 1).length, 0, 'copies on the original');
    },
  },
  {
    name: 'the bar of the click order tells what to do',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await shape(app, 'tool.rect', -30, -20, -10, 0);
      await shape(app, 'tool.rect', 5, -20, 25, 0);
      ok(await command(app, 'arrange.clickOrder'), 'the click order starts');
      const [words, room, needed] = await app.ev(`(() => { const e = document.querySelector('.k-arr-bar-text'); return [e.textContent, e.clientWidth, e.scrollWidth]; })()`);
      ok(room >= needed, `room for "${words}": ${room} of ${needed} pixels`);
    },
  },
  {
    name: 'click order from the bottom up',
    upright: true,
    async run(app) {
      await four(app);
      await each(app, { 'arrange.clickOrder': order([], [0, 3, 1, 2], {
        async then(app, { objects }) {
          for (const i of [3, 1]) await tapAt(app, middle(objects[i]));
          await app.press(/^Apply order$/, '.k-arr-bar button');
        },
      }) });
    },
  },
];
