// The properties panel and the sewing order, by finger. Most of it is tables: each line uses one control and names every
// value of the design it may change; nothing else may change, the stitches must follow, and one Undo gives back what was.
import { equal, ok, sleep, until } from '../page.mjs';
import { drawPicture } from '../pictures.mjs';
import { addText, command, design, intoEditor, stitches } from '../steps.mjs';

// ---------------------------------------------------------------- the panel

const P = '.k-properties';
const exact = (name) => (name instanceof RegExp ? name : new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`));
const quoted = (s) => s.replace(/"/g, '\\"');
/** The part of the panel a place names: 'locks > Advanced' is the group and the small folds to open in it. */
const part = (place) => `${P} [data-group="${place.split(' > ')[0]}"]`;

/** Opens the properties; a phone keeps them closed until they are asked for. */
async function properties(app) {
  if (!((await app.box(P))?.h > 40)) await app.press(/^(Properties$|Show the properties panel)/, '.k-sheetbar button, .k-props-strip button');
  await until('the properties', async () => (await app.box(P))?.h > 40);
}
/** Opens a group of the panel and the folds inside it. */
async function show(app, place) {
  await properties(app);
  const [group, ...folds] = place.split(' > ');
  const opens = async (name, sel) => {
    const closed = () => app.ev(`[...document.querySelectorAll('${sel}')].find((e) => ${exact(name)}.test(e.textContent.trim()))?.getAttribute('aria-expanded') !== 'true'`);
    if (!(await closed())) return;
    await app.press(exact(name), sel);
    await until(`${place} to open`, async () => !(await closed()));
  };
  await opens(/^/, `${part(group)} .k-group-toggle`);
  for (const f of folds) await opens(f, `${part(group)} .k-disclosure-btn`);
}
/** A tap beside the shapes, on the canvas itself: on a tablet the free place of emptySpot is so close to the button of the rulers that this one opens. */
async function tapBeside(app) {
  const spot = await until('a free place on the canvas', () => app.ev(`(() => {
    const r = document.querySelector('.k-canvas').getBoundingClientRect();
    const free = (x, y) => document.elementFromPoint(x, y)?.matches('.k-canvas');
    for (const far of [40, 24, 12, 8])
      for (let y = Math.max(r.top, 16) + far; y < Math.min(r.bottom, visualViewport.offsetTop + visualViewport.height) - far; y += 6)
        for (let x = r.left + far + 2; x < r.right - far; x += 10)
          if ([-far, 0, far].every((d) => free(x + d, y) && free(x, y + d))) return [x, y];
    return null;
  })()`));
  await app.tap(...spot);
}
/** Puts the on-screen keyboard away: on an iPhone the number keys have no Enter. */
async function doneTyping(app) {
  await tapBeside(app);
  await until('the end of typing', async () => !(await app.typing()));
}

// ---------------------------------------------------------------- what a finger does with a control

const press = (place, name, sel = 'button') => async (app) => { await show(app, place); await app.press(exact(name), `${part(place)} ${sel}`); };
const flip = (place, name) => press(place, name, '[role=switch]');
const pick = (place, name, list) => press(place, name, `${list ? `[aria-label="${quoted(list)}"] ` : ''}[role=radio]`);
const choose = (place, list, entry) => async (app) => { await show(app, place); await app.choose(`${part(place)} select[aria-label="${quoted(list)}"]`, exact(entry)); };
const write = (place, name, text, field = 'input:not([type=range])') => async (app) => {
  await show(app, place);
  await app.press(exact(name), `${part(place)} ${field}`);
  await until(`the field ${name}`, () => app.typing());
  await app.settle();
  await app.write(app.kind === 'ios' ? String(text).replace(',', '.') : text); // the number keys of an English iPhone have no comma
  await doneTyping(app);
};
/** Pulls the knob of a slider to a part of its way (0…1). */
const slide = (place, name, to) => async (app) => {
  await show(app, place);
  const sel = `${part(place)} input[type=range]`;
  const { x, y, w } = await app.reach(exact(name), sel);
  const at = await app.ev(`(() => { const e = [...document.querySelectorAll('${sel}')].find((e) => e.getAttribute('aria-label') === ${JSON.stringify(name)}); return (e.value - e.min) / (e.max - e.min); })()`);
  const px = (v) => x - w / 2 + 8 + (w - 16) * v;
  await app.drag(px(at), y, px(to), y);
};

// ---------------------------------------------------------------- the result

/** The design and what is sewn: how many stitches, and a number that differs when one of them lies elsewhere. */
async function state(app) {
  const sewn = await app.ev(`(async () => {
    const { invoke } = window.__TAURI_INTERNALS__ ?? {};
    let steps;
    if (invoke) {
      const frame = new Uint8Array(await invoke('pattern', { doc: (await invoke('document_list')).active })).buffer;
      steps = frame.slice(8 + new DataView(frame).getUint32(4, true)); // the apps put a JSON head before the steps
    } else steps = (await (await window.__kasnak.listDocuments())[0].pattern()).buffer.slice(0);
    const words = new Uint32Array(steps); // x, y and the kind of each step; kind 0 = a stitch
    let sum = 7, count = 0;
    words.forEach((v, i) => { sum = Math.imul(sum ^ v, 16777619); if (i % 3 === 2 && !(v & 255)) count++; });
    return { count, sum };
  })()`);
  return { ...sewn, design: await design(app) };
}
const plain = (v) => JSON.stringify(v ?? null, (k, x) => (typeof x === 'number' ? Math.round(x * 1e4) / 1e4 : x));
const map = (v) => !!v && typeof v === 'object' && (!Array.isArray(v) || v.some((x) => x && typeof x === 'object'));
/** The names of all values that differ: 'objects.0.stitch.spacing'. A list that got longer or shorter is one value. */
function differ(a, b, at = []) {
  if (plain(a) === plain(b)) return [];
  if (!map(a) || !map(b) || Array.isArray(a) !== Array.isArray(b) || (Array.isArray(a) && a.length !== b.length)) return [at.join('.')];
  return [...new Set([...Object.keys(a), ...Object.keys(b)])].flatMap((k) => differ(a[k], b[k], [...at, k]));
}
const value = (d, path) => path.split('.').reduce((v, k) => v?.[k], d);
/** `expected` = { name of a value: what it is now, or a test of it }; without the object's number it is of the first object. */
function changed(before, after, expected) {
  const left = new Set(differ(before, after));
  const wrong = [];
  for (const [name, is] of Object.entries(expected)) {
    const path = /^(objects|palette|settings|meta|groups|colorways|motifs|styles|backdrop)\b/.test(name) ? name : `objects.0.${name}`;
    const hit = [...left].filter((p) => p === path || p.startsWith(`${path}.`));
    hit.forEach((p) => left.delete(p));
    const now = value(after, path);
    if (!hit.length) wrong.push(`${name} is still ${plain(now)}`);
    else if (typeof is === 'function' ? !is(now, value(before, path)) : plain(now) !== plain(is)) wrong.push(`${name} is ${plain(now).slice(0, 200)}${typeof is === 'function' ? '' : ` instead of ${plain(is).slice(0, 200)}`}`);
  }
  for (const p of left) wrong.push(`${p} changed too, to ${plain(value(after, p)).slice(0, 100)}`);
  if (wrong.length) throw new Error(wrong.join('; '));
}
/** How the stitches changed. */
const SEWN = {
  '>': (a, b) => b.count > a.count,
  '<': (a, b) => b.count < a.count,
  '≠': (a, b) => b.sum !== a.sum,
  '=': (a, b) => b.sum === a.sum && b.count === a.count,
};

/** Fails with everything that was found wrong. */
const report = (wrong) => { if (wrong.length) throw new Error(`${wrong.length} faults:\n  - ${wrong.join('\n  - ')}`); };

const undo = (app) => app.press(/^Undo/, '.k-topbar button');
/**
 * The lines of a table one after the other: [name, what the finger does, what changes in the design, how the stitches
 * change, lines that start from this one]. Each is taken back with one Undo. Returns what was wrong.
 */
async function lines(app, table, at = '') {
  const wrong = [];
  for (const [name, act, expected, sewn, inner] of table) {
    const before = await state(app);
    const fault = async (e) => {
      wrong.push(`${at}${name}: ${e.message}`);
      await app.shot(`${app.shots}-${`${at}${name}`.replace(/\W+/g, '-')}.png`).catch(() => {});
      if (await app.typing()) await doneTyping(app).catch(() => {});
    };
    try {
      await act(app);
      let why;
      let after = await until('the change', async () => { const s = await state(app); try { changed(before.design, s.design, expected); return s; } catch (e) { why = e.message; return null; } }, 5000)
        .catch(() => { throw new Error(why); });
      // the design changes while the finger still drags, the stitches come a moment later
      if (sewn) await until('the stitches', async () => SEWN[sewn](before, after = await state(app)), 6000).catch(() => {});
      if (sewn && !SEWN[sewn](before, after)) throw new Error(`stitches ${sewn} expected, they are ${before.count} → ${after.count}${before.sum === after.sum ? ', the same ones' : ''}`);
      if (inner) wrong.push(...(await lines(app, inner, `${at}${name} › `)));
    } catch (e) { await fault(e); }
    try {
      for (let steps = 0; differ(before.design, (await state(app)).design).length; steps++) {
        if (steps) await fault(new Error(`one Undo is not enough: ${differ(before.design, (await state(app)).design)}`));
        if (steps > 4) throw new Error(`${at}${name}: Undo does not give back what was`);
        await undo(app);
        await until('Undo', async () => !differ(before.design, (await state(app)).design).length, 3000).catch(() => {});
      }
      if (!SEWN['='](before, await state(app))) throw new Error('other stitches after Undo');
    } catch (e) { await fault(e); if (/does not give back/.test(e.message)) report(wrong); }
  }
  return wrong;
}
/** A scenario that is one table; `begin` makes the design it starts from. */
const table = (begin, rows) => async (app) => {
  await begin(app);
  const all = rows.flat();
  report(await lines(app, all));
  const { count } = await state(app);
  await until(`${count} stitches in the status bar`, async () => (await stitches(app)) === count);
  return `${all.length} lines`;
};

// ---------------------------------------------------------------- designs to start from

const TOOLS = { rect: 'shapes', ellipse: 'shapes', line: 'lines', satin: 'lines', column: 'lines' };
async function tool(app, id) {
  await app.press(/./, `.k-gtab[data-group="${TOOLS[id]}"]`);
  await app.press(/./, `.k-gtab-pop [data-tool="${id}"]`);
  await until(`the tool ${id}`, () => app.ev(`!document.querySelector('.k-gtab-pop')`));
}
/** Where a place of the design (mm from the middle of the hoop) is on the screen. */
const at = (app, [x, y]) => app.ev(`(() => { const m = document.querySelector('.k-canvas-overlay > g[transform]').getScreenCTM(); return [m.a * ${x} + m.e, m.d * ${y} + m.f]; })()`);
/** A tap on a place of the design; a message that lies over it goes by itself. */
async function tapAt(app, place) {
  const [x, y] = await at(app, place);
  await until(`nothing to lie over ${place}`, () => app.ev(`!document.elementFromPoint(${x}, ${y})?.closest('.k-toasts')`));
  await app.tap(x, y);
}
const shown = (app, sel) => app.ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
const count = async (app) => (await design(app)).objects.length;

async function drawShape(app, id, from, to) {
  const n = await count(app);
  await tool(app, id);
  await app.drag(...(await at(app, from)), ...(await at(app, to)));
  await until(`the ${id}`, async () => (await count(app)) === n + 1);
}
async function drawLine(app, id, places) {
  const n = await count(app);
  await tool(app, id);
  for (const p of places) await tapAt(app, p);
  await app.press(/^Done$/, '.k-tool-options button');
  await until(`the ${id}`, async () => (await count(app)) === n + 1);
}
const narrow = async (app) => { await intoEditor(app); await drawShape(app, 'ellipse', [-5, -25], [5, 15]); };
const shape = async (app) => { await intoEditor(app); await drawShape(app, 'rect', [-20, -25], [20, 15]); };
const line = async (app) => { await intoEditor(app); await drawLine(app, 'line', [[-30, 5], [0, -25], [30, 5]]); };
const text = async (app) => { await intoEditor(app); await addText(app, 'Ada'); await app.press(/^Done$/); await until('the text', async () => (await design(app)).objects[0]?.shape.text === 'Ada'); };

// ---------------------------------------------------------------- the tables

const between = (a, b) => (v) => v >= a && v <= b;

/** Rows that every object has: how the thread is fastened at both ends. */
const LOCKS = [
  ['no tie-in', flip('locks', 'Tie-in at the start'), { 'locks.tie_in': false }, '<'],
  ['no tie-off', flip('locks', 'Tie-off at the end'), { 'locks.tie_off': false }, '<'],
  ['style of the tie-in: triangle', choose('locks > Advanced', 'Style', 'Triangle'), { 'locks.style': 'triangle' }, '≠'],
  ['style of the tie-in: back and forth', choose('locks > Advanced', 'Style', 'Back and forth'), { 'locks.style': 'back_and_forth' }, '≠'],
  ['style of the tie-in: none', choose('locks > Advanced', 'Style', 'None'), { 'locks.style': 'none' }, '<'],
  ['length of the tie-in', write('locks > Advanced', 'Length', 0.5), { 'locks.length': 0.5 }, '≠'],
  ['stitches of the tie-in', write('locks > Advanced', 'Stitches', 5), { 'locks.count': 5 }, '>'],
  ['style of the tie-off', choose('locks > Tie-off differs', 'Tie-off style', 'Triangle'), { 'locks.tie_off_style': 'triangle' }, '≠'],
  ['length of the tie-off', write('locks > Tie-off differs', 'Tie-off length', 1.2), { 'locks.tie_off_length': 1.2 }, '≠'],
  ['stitches of the tie-off', write('locks > Tie-off differs', 'Tie-off stitches', 6), { 'locks.tie_off_count': 6 }, '>'],
  ['tie-off like the tie-in', flip('locks > Tie-off differs', 'Own tie-off settings'), { 'locks.tie_off_style': null, 'locks.tie_off_length': null, 'locks.tie_off_count': null }, '≠'],
];

/** Rough edges and the gradient, for fills and satins; `side` = the name of one edge. */
const EFFECTS = (side) => [
  ['rough edge', flip('effects', 'Rough edge'), { 'stitch.rough_edge': (v) => v.amount > 0 && v.sides === 'both' }, '≠', [
    ['depth', write('effects', 'Depth', 3), { 'stitch.rough_edge.amount': 3 }, '≠'],
    ['depth with the slider', slide('effects', 'Depth', 0.9), { 'stitch.rough_edge.amount': between(4, 5) }, '≠'],
    ['randomness', write('effects', 'Randomness', 10), { 'stitch.rough_edge.randomness': 0.1 }, '≠'],
    ['one side', pick('effects', side, 'Edges'), { 'stitch.rough_edge.sides': 'a' }, '≠'],
  ]],
  ['gradient', flip('effects', 'Gradient density'), { 'stitch.density_profile': { stops: [{ at: 0, factor: 1 }, { at: 1, factor: 3 }] } }, '<', [
    ['fade in', press('effects', 'Fade in'), { 'stitch.density_profile': { stops: [{ at: 0, factor: 3 }, { at: 1, factor: 1 }] } }, '≠'],
    ['light middle', press('effects', 'Light middle'), { 'stitch.density_profile': { stops: [{ at: 0, factor: 1 }, { at: 0.5, factor: 2.5 }, { at: 1, factor: 1 }] } }, '≠'],
    ['one more point', press('effects', 'Add point'), { 'stitch.density_profile.stops': (v) => v.length === 3 && v[1].at === 0.5 && v[1].factor === 2 }, null, [
      ['its place', async (app) => { await chosenPoint(app, 2); await write('effects', 'Position', 20)(app); }, { 'stitch.density_profile.stops.1.at': 0.2 }, '≠'],
      ['one point less', press('effects', 'Remove point'), { 'stitch.density_profile.stops': (v) => v.length === 2 }],
    ]],
    ['spacing of the point', write('effects', 'Spacing', 2), { 'stitch.density_profile.stops.0.factor': 2 }, '<'],
    ['a point pulled down', pullPoint, { 'stitch.density_profile.stops.0.factor': (v) => v > 1.5 }, '<'],
  ]],
];
const chosenPoint = async (app, n) => { await show(app, 'effects'); await app.press(new RegExp(`^Point ${n}\\b`), `${P} .k-density-stop`); };
/** The first point of the gradient's curve, pulled 30 px down. */
async function pullPoint(app) {
  await show(app, 'effects');
  const p = await app.reach(/^Point 1/, `${P} .k-density-stop`);
  await app.drag(p.x, p.y, p.x, p.y + 30);
}

const FILL = [
  ['a quick angle', press('stitch', '90°'), { 'stitch.angle_deg': 90 }, '≠'],
  ['angle in numbers', write('stitch', 'Angle', 30), { 'stitch.angle_deg': 30 }, '≠'],
  ['angle with the slider', slide('stitch', 'Angle', 0.9), { 'stitch.angle_deg': between(155, 168) }, '≠'],
  ['angle with the dial', dial, { 'stitch.angle_deg': between(85, 95) }, '≠'],
  ['density in numbers', write('stitch', 'Density (row spacing)', 0.8), { 'stitch.spacing': 0.8 }, '<'],
  ['density with a comma', write('stitch', 'Density (row spacing)', '0,3'), { 'stitch.spacing': 0.3 }, '>'],
  ['density with the slider', slide('stitch', 'Density (row spacing)', 0.9), { 'stitch.spacing': between(0.88, 0.97) }, '<'],
  ['stitch length', write('stitch', 'Stitch length', 2), { 'stitch.stitch_length': 2 }, '>'],
  ['stitch length with the slider', slide('stitch', 'Stitch length', 0.9), { 'stitch.stitch_length': between(6, 7) }, '<'],
  ['too much is held at the limit', write('stitch', 'Stitch length', 99), { 'stitch.stitch_length': 12 }, '<'],
  ['keep hidden stitching', flip('stitch', 'Remove hidden stitching'), { remove_overlaps: false }],
  ['keep hidden edge runs', flip('stitch', 'Skip hidden edge runs'), { skip_hidden_edge_run: false }],
  ['radial', flip('stitch > Patterns and direction', 'Radial (rows from a centre)'), { 'stitch.radial_centre': (p) => Math.hypot(p.x, p.y + 5) < 1 }, '≠'],
  ['fill pattern', pattern('Brick'), { 'stitch.texture': (t) => t.scale > 0 && /brick/.test(t.pattern) }, '≠', [
    ['its size', write('stitch > Patterns and direction', 'Pattern size', 20), { 'stitch.texture.scale': 20 }, '≠'],
    ['its angle', slide('stitch > Patterns and direction', 'Pattern angle', 0.75), { 'stitch.texture.angle_deg': between(35, 55) }, '≠'],
    ['another one', pattern('Waves'), { 'stitch.texture.pattern': (v) => /wave/.test(v) }, '≠'],
    ['no pattern again', pattern('None'), { 'stitch.texture': null }, '≠'],
  ]],
  ['stagger', choose('advanced', 'Stagger pattern', '1/2'), { 'stitch.stagger': 2 }, '≠'],
  ['pull compensation', write('advanced', 'Pull compensation', 0.8), { 'stitch.pull_comp': 0.8 }, '≠'],
  ['random needle points', write('advanced', 'Random needle points', 50), { 'stitch.random_offset': 0.5 }, '≠'],
  ['shortest piece of a row', write('advanced', 'Shortest row piece', 2), { 'stitch.min_segment': 2 }, '≠'],
  ['travel inset', write('advanced', 'Travel inset', 1.5), { 'stitch.travel_inset': 1.5 }],
  ['no underlay', pick('underlay', 'None'), { 'underlay.mode': 'none' }, '<'],
  ...EFFECTS('Row starts'),
];
/** From where the finger comes down on the dial round to below its middle. */
async function dial(app) {
  await show(app, 'stitch');
  const { x, y } = await app.reach(/dial/, `${P} .k-angle-dial`);
  await app.drag(x + 10, y, x, y + 14);
}
function pattern(name) {
  return async (app) => {
    await show(app, 'stitch > Patterns and direction');
    await app.press(/^Fill pattern/, `${P} .k-decor-motif-btn`);
    await app.press(exact(name), '.k-decor-motif-pop [role=radio]');
  };
}

const SATIN = [
  ['lean', write('stitch', 'Lean', 15), { 'stitch.lean_deg': 15 }, '≠'],
  ['zig-zag even', pick('stitch', 'Even', 'Zig-zag'), { 'stitch.zigzag': 'even' }],
  ['zig-zag straight', pick('stitch', 'Straight', 'Zig-zag'), { 'stitch.zigzag': 'straight' }, '≠'],
  ['top in S-stitch', pick('stitch', 'S-stitch', 'Top'), { 'stitch.top': 's_stitch' }, '≠'],
  ['top open', pick('stitch', 'Open zig-zag', 'Top'), { 'stitch.top': 'zigzag' }, '≠'],
  ['one angle', pick('stitch', 'Fixed', 'Stitch angle'), { 'stitch.angle_deg': (v) => typeof v === 'number' }, null, [
    ['another angle', write('stitch', 'Angle', 60), { 'stitch.angle_deg': 60 }, '≠'],
    ['automatic again', pick('stitch', 'Automatic', 'Stitch angle'), { 'stitch.angle_deg': null }],
  ]],
  ['density', write('stitch', 'Density (stitch spacing)', 0.7), { 'stitch.spacing': 0.7 }, '<'],
  ['density with the slider', slide('stitch', 'Density (stitch spacing)', 0.9), { 'stitch.spacing': between(0.7, 0.78) }, '<'],
  ['automatic density', flip('stitch', 'Automatic density'), { 'stitch.auto_spacing': (v, was) => v === !was }, '≠'],
  ['pull compensation', write('advanced', 'Both sides', 0.9), { 'stitch.pull_comp': 0.9 }, '≠'],
  ['pull compensation of each side', press('advanced', 'Per side'), { 'stitch.pull_comp_sides': (v) => v.length === 2 && v[0] === v[1] }, '=', [
    ['side A', write('advanced', 'Side A', 1), { 'stitch.pull_comp_sides': (v, was) => v[0] === 1 && v[1] === was[1] }, '≠'],
    ['side B', write('advanced', 'Side B', 0), { 'stitch.pull_comp_sides': (v, was) => v[1] === 0 && v[0] === was[0] }, '≠'],
  ]],
  ['pull compensation in percent', write('advanced', 'Pull compensation (% of width)', 30), { 'stitch.pull_comp_percent': 30 }, '≠'],
  ['short stitches', flip('advanced', 'Short stitches on curves'), { 'stitch.short_stitches': (v, was) => v === !was }],
  ['push compensation', pick('advanced', 'Set', 'Push compensation'), { 'stitch.push_comp': 0.2 }, null, [
    ['how much', write('advanced', 'Shorten ends by', 1), { 'stitch.push_comp': 1 }],
  ]],
  ['raised layers', write('effects', 'Raised layers', 3), { 'stitch.layers': 3 }, '>'],
  ['rows along the column', flip('effects', 'Rows along the column'), { 'stitch.along': true }, '≠'],
  ['no underlay', pick('underlay', 'None'), { 'underlay.mode': 'none' }, '<'],
];
/** A line in satin has these too, and a shape whose border is sewn. */
const WIDTH = [
  ['width', write('stitch', 'Width', 6), { 'stitch.width': 6 }, '≠'],
  ['width with the slider', slide('stitch', 'Width', 0.8), { 'stitch.width': between(9, 10.5) }, '≠'],
  ...['Mitre', 'Cap', 'Overlap'].map((c) => [`corners: ${c}`, pick('advanced', c, 'Corners'), { 'stitch.corner': c.toLowerCase() }, '≠']),
];
const BORDER = [['along the outline', pick('stitch', 'Border along the outline', 'Satin on this shape'), { 'stitch.centre_line': true }, '≠', WIDTH.slice(0, 2)]];

const look = (name) => pick('stitch', name, 'Line look');
const RUN = [
  ['stitch length', write('stitch', 'Stitch length', 1.5), { 'stitch.length': 1.5 }, '>'],
  ['stitch length with the slider', slide('stitch', 'Stitch length', 0.8), { 'stitch.length': between(4.7, 5.3) }, '<'],
  ['three times', choose('stitch', 'Line style', 'Triple (bean)'), { 'stitch.repeats': 3 }, '>'],
  ['passes', write('stitch', 'Passes', 2), { 'stitch.passes': 2 }, '>'],
  ['backstitch', look('Back'), { 'stitch.style': { type: 'back' } }, '>'],
  ['stem stitch', look('Stem'), { 'stitch.style': (v) => v.type === 'stem' }, '≠', [
    ['its band', write('stitch', 'Band width', 3), { 'stitch.style.width': 3 }, '≠'],
  ]],
  ['blanket stitch', look('Blanket'), { 'stitch.style': (v) => v.type === 'blanket' }, '≠', [
    ['its teeth', write('stitch', 'Tooth length', 5), { 'stitch.style.tooth_length': 5 }, '≠'],
    ['between the teeth', write('stitch', 'Tooth spacing', 5), { 'stitch.style.spacing': 5 }, '<'],
    ['on the other side', flip('stitch', 'Teeth on the other side'), { 'stitch.style.flip': true }, '≠'],
  ]],
  ['alternating', look('Alternating'), { 'stitch.style': (v) => v.type === 'alternating' }, '>', [
    ['how often', write('stitch', 'Triple every', 5), { 'stitch.style.every': 5 }, '<'],
  ]],
  ['hand-made', look('Hand-made'), { 'stitch.style': (v) => v.type === 'handmade' }, '≠', [
    ['how irregular', write('stitch', 'Irregularity', 100), { 'stitch.style.randomness': 1 }, '≠'],
  ]],
];

const TEXT = [
  ['the words', write('text', /^/, 'Ada B', 'textarea'), { 'shape.text': 'Ada B' }, '>'],
  ['height', write('text', 'Letter height', 30), { 'shape.height_mm': 30 }, '>'],
  ['two lines', write('text', /^/, 'Ada\nBo', 'textarea'), { 'shape.text': 'Ada\nBo' }, '>', [
    ['their distance', write('text', 'Line spacing', 2), { 'shape.line_spacing': 2 }, '≠'],
  ]],
  ['height with the slider', slide('text', 'Letter height', 0.2), { 'shape.height_mm': between(22, 30) }, '>'],
  ['align left', pick('text', /Left/, 'Alignment'), { 'shape.align': 'left' }, '≠'],
  ['align right', pick('text', /Right/, 'Alignment'), { 'shape.align': 'right' }, '≠'],
  ['on an arc', pick('text', 'Arc', 'Baseline'), { 'shape.baseline': (v) => v.type === 'arc' && v.clockwise }, '≠', [
    ['its radius', write('text', 'Radius', 25), { 'shape.baseline.radius': 25 }, '≠'],
    ['the other way round', pick('text', 'Down', 'Arc direction'), { 'shape.baseline.clockwise': false }, '≠'],
  ]],
  ['on a circle', pick('text', 'Circle', 'Baseline'), { 'shape.baseline': (v) => v.type === 'circle' }, '≠'],
  ['letter spacing', write('text', 'Letter spacing', 3), { 'shape.letter_spacing': 3 }, '≠'],
  ['letters in satin', choose('text', 'Letters sewn as', 'Satin'), { 'shape.glyph_stitch': 'satin' }],
  ['letters in running stitch', choose('text', 'Letters sewn as', 'Running stitch'), { 'shape.glyph_stitch': 'run' }, '<'],
  ['hollow letters', choose('text', 'Letters sewn as', 'Outline'), { 'shape.glyph_stitch': 'outline' }, '≠'],
  ['one angle', pick('text', 'Fixed', 'Stitch angle'), { 'shape.angle_deg': (v) => typeof v === 'number' }, '≠', [
    ['another angle', press('text', '90°'), { 'shape.angle_deg': 90 }, '≠'],
  ]],
  ['weight', write('text', 'Weight', 1.6), { 'shape.weight': 1.6 }, '≠'],
  ['letters on top of each other', flip('text', 'Vertical (letters stacked)'), { 'shape.vertical': true }, '≠'],
  ['from the middle', pick('text', 'Centre out', 'Letter order'), { 'shape.letter_order': 'centre_out' }, '≠'],
  ['border', flip('text > Effects', 'Border'), { 'shape.border': { stitch: 'satin', width: 1.5, offset: 1, thread: null } }, '>', [
    ['in triple stitch', pick('text', 'Triple', 'Border stitch'), { 'shape.border.stitch': 'bean' }, '<'],
    ['its width', write('text', 'Width', 3), { 'shape.border.width': 3 }, '≠'],
    ['its distance', write('text', 'Distance', 3), { 'shape.border.offset': 3 }, '≠'],
    ['its thread', press('text', /Red/, '[aria-label="Border thread"] button'), { 'shape.border.thread': 2 }],
  ]],
  ['shadow', flip('text > Effects', 'Shadow'), { 'shape.shadow': { offset: { x: 0.8, y: 0.8 }, stitch: 'fill', thread: null } }, '>', [
    ['as an outline', pick('text', 'Outline', 'Shadow stitch'), { 'shape.shadow.stitch': 'run' }, '<'],
    ['further right', write('text', 'Shift right', 3), { 'shape.shadow.offset.x': 3 }, '≠'],
    ['above the letters', write('text', 'Shift down', -2), { 'shape.shadow.offset.y': -2 }, '≠'],
  ]],
  ['alternating colours', flip('text > Effects', 'Alternating colours'), { 'shape.alternate_threads': [0, 1] }, null, [
    ['a third colour', press('text', 'Add colour'), { 'shape.alternate_threads': [0, 1, 2] }],
  ]],
  ['its thread', press('stitch', /Royal Blue/, '.k-swatch'), { thread: 3 }],
  ['no underlay', pick('underlay', 'None'), { 'underlay.mode': 'none' }, '<'],
  ['no tie-off', flip('locks', 'Tie-off at the end'), { 'locks.tie_off': false }, '<'],
];

const asSatin = (begin) => async (app) => {
  await begin(app);
  await pick('stitch', 'Satin')(app);
  await until('the satin', async () => (await design(app)).objects[0].stitch.type === 'satin');
};

const top = (name) => async (app) => { await properties(app); await app.press(exact(name), `${P} .k-object-top button`); };
/** What stands above the groups. */
const HEAD = [
  ['its name', async (app) => {
    await properties(app);
    await app.press(/^Name$/, `${P} .k-name-input`);
    await until('the name field', () => app.typing());
    await app.settle();
    await app.write('Pocket');
    await doneTyping(app);
  }, { name: 'Pocket' }, '='],
  ['hidden', top('Hide'), { visible: false }, '<'],
  ['locked', top('Lock'), { locked: true }, '='],
  ['only a guide', top(/^Guide/), { guide: true }, '<'],
  ['a satin border', top('Add satin border'), { objects: (v, was) => v.length === 2 && v[0].id === was[0].id && v[1].stitch.type === 'satin' }, '>'],
  ['twice', chosen(top('Duplicate')), { objects: (v) => v.length === 2 && plain(v[1].stitch) === plain(v[0].stitch) && v[1].id !== v[0].id }, '>'],
  ['a style', chosen(async (app) => { await top(/^Style: /)(app); await app.press(/^Towel fill/, '.k-style-menu [role=menuitem]'); }), { stitch: () => true, underlay: () => true }, '≠'],
  ['deleted', chosen(top('Delete')), { objects: (v) => !v.length }, '<'],
];
/** Undo of a new object leaves nothing selected: a tap on the shape takes it again. */
function chosen(act) {
  return async (app) => {
    if (!(await shown(app, `${P} .k-name-input`))) { await tapAt(app, [0, -5]); await until('the shape to be selected', () => shown(app, `${P} .k-name-input`)); }
    await act(app);
  };
}

// ---------------------------------------------------------------- nothing selected: the settings of the design

const words = (app, sel) => app.ev(`(document.querySelector(${JSON.stringify(sel)})?.textContent ?? '').replace(/\\s+/g, ' ').trim()`);
/** Taps beside the shapes until nothing is selected. */
async function nothing(app) {
  const none = async () => !(await shown(app, '.k-canvas-overlay :is(.k-outline-selected, .k-bbox)'));
  if (await none()) return;
  await tapBeside(app);
  await until('nothing selected', none);
}
/** Two shapes 5 mm apart, nothing selected; a tap at SECOND takes the later one. */
const SECOND = [-10, -12];
const twoShapes = async (app) => {
  await intoEditor(app);
  await drawShape(app, 'rect', [5, -25], [30, 0]);
  await drawShape(app, 'ellipse', [-20, -25], [0, 0]);
  await nothing(app);
};
const twoLines = async (app) => {
  await intoEditor(app);
  await drawLine(app, 'line', [[-30, -20], [-5, -20]]);
  await drawLine(app, 'line', [[2, -20], [27, -20]]);
  await nothing(app);
};
const JUMPS = 'design.fabric > Jumps and trims';
const POINTS = 'design.fabric > Start and end point';
const GAPS = [
  ['travel further', write(JUMPS, 'Travel up to', 10), { 'settings.travel_threshold': 10 }, '≠', [
    ['in shorter stitches', write(`${JUMPS} > Advanced`, 'Travel stitch length', 1), { 'settings.travel_length': 1 }, '>'],
  ]],
  ['trims of its own', flip(JUMPS, /^Use the machine’s trim setting/), { 'settings.trim_threshold': (v) => v > 0 }, null, [
    ['only long jumps', write(JUMPS, 'Trim jumps longer than', 20), { 'settings.trim_threshold': 20 }, '≠'],
  ]],
];
const DESIGN = [
  ['its name', write('design.general', /^/, 'Roses', '#k-design-name'), { 'meta.name': 'Roses' }, '='],
  ['its author', write('design.general > Info and notes', /^/, 'Ada', '#k-design-author'), { 'meta.author': 'Ada' }, '='],
  ['its notes', write('design.general > Info and notes', /^/, 'For the towel', '#k-design-notes'), { 'meta.notes': 'For the towel' }, '='],
  ['another machine', async (app) => { await press('design.machine', /^Machine: /)(app); await app.press(/^Brother \/ Baby Lock/, '.k-machine-popover button'); }, { 'settings.machine': (v) => /pes/.test(v) }],
  ['another hoop', choose('design.machine', 'Hoop', /^240/), { 'settings.hoop': '240x150' }],
  ['a hoop of its own', async (app) => {
    await press('design.machine', 'Add hoop')(app);
    await write('design.machine', /^/, 'Round the sleeve', 'input[placeholder^="e.g. Magnetic"]')(app);
    await write('design.machine', 'Sewing width', 150)(app);
    await write('design.machine', 'Sewing height', 80)(app);
    await press('design.machine', 'Add and use')(app);
  }, { 'settings.hoop': (v) => !!v, 'settings.custom_hoop': (h) => h.name === 'Round the sleeve' && h.width === 150 && h.height === 80 }],
  ['basting first', pick('design.machine', 'First', 'Basting'), { 'settings.basting': 'first' }, '>', [
    ['further out', write('design.machine', 'Distance outside the design', 10), { 'settings.basting_margin': 10 }, '≠'],
    ['at the first stop', pick('design.machine', 'At the first stop', 'Basting'), { 'settings.basting': 'before_first_stop' }],
  ]],
  ['another fabric', choose('design.fabric', 'Fabric', /^Towel/), { 'settings.fabric': (v) => /towel|terry/.test(v) }, '≠'],
  ['a fabric of its own', async (app) => {
    await press('design.fabric', 'Save as my fabric')(app);
    await write('design.fabric', 'Density factor', 2)(app);
    await press('design.fabric', 'Save and use')(app);
  }, { 'settings.fabric': (v) => !!v, 'settings.custom_fabric': () => true }, '<'],
  ['sewn as listed', flip(JUMPS, 'Sew exactly as listed'), { 'settings.sew_as_listed': true }],
  ['start at the middle', pick(POINTS, 'Hoop centre', 'Start'), { 'settings.start': { type: 'centre' } }],
  ['start at a point', async (app) => { await pick(POINTS, 'Point', 'Start')(app); await tapAt(app, [-38, 30]); }, { 'settings.start': (v) => v.type === 'point' && Math.hypot(v.at.x + 38, v.at.y - 30) < 2 }, '≠'],
  ['end at a point', async (app) => { await pick(POINTS, 'Point', 'End')(app); await press(POINTS, 'Type X / Y')(app); }, { 'settings.end': { type: 'point', at: { x: 0, y: 0 } } }, '≠', [
    ['typed', write(POINTS, 'End X', 20), { 'settings.end.at.x': 20 }, '≠'],
    ['picked on the canvas', pickPoint, { 'settings.end.at': (p) => Math.hypot(p.x - 38, p.y - 36) < 2 }, '≠'],
  ]],
  ['lace', flip('design.decor', 'Free-standing lace'), { 'settings.lace': true }],
];
async function pickPoint(app) {
  await press(POINTS, 'Pick on canvas')(app);
  await tapAt(app, [38, 36]); // far from the shapes: a point near an edge of one snaps to it
}

const PICTURE = [
  ['hidden', press('design.backdrop', 'Hide tracing image'), { 'backdrop.visible': false }, '='],
  ['unlocked', flip('design.backdrop', 'Locked'), { 'backdrop.locked': false }, '='],
  ['paler', write('design.backdrop', 'Opacity', 30), { 'backdrop.opacity': 0.3 }, '='],
  ['paler with the slider', slide('design.backdrop', 'Opacity', 0.9), { 'backdrop.opacity': between(0.85, 0.95) }, '='],
  ['taken away', press('design.backdrop', 'Remove'), { backdrop: null }, '='],
];

/** Gives the app the file it asks for. */
async function give(app, path) {
  if (app.kind !== 'browser') return app.pickFile(/^leaf/);
  const file = await until('the question for a file', async () => (await app.send('Runtime.evaluate', { expression: `document.querySelector('body > input[type=file]')` })).result.objectId);
  await app.send('DOM.setFileInputFiles', { files: [path], objectId: file });
}

/** What a new object is made of: [the list, its entry, the tool, what its stitch must be]. */
const NEW = [
  ['New fills', 'Satin (columns)', 'rect', (s) => s.type === 'satin' && !s.centre_line],
  ['New fills', 'Fill', 'ellipse', (s) => s.type === 'fill'],
  ['New lines', 'Triple run', 'line', (s) => s.type === 'run' && s.repeats === 3],
  ['New lines', 'Backstitch', 'line', (s) => s.style.type === 'back'],
  ['New lines', 'Stem stitch', 'line', (s) => s.style.type === 'stem'],
  ['New lines', 'Blanket stitch', 'line', (s) => s.style.type === 'blanket'],
  ['New lines', 'Hand-made look', 'line', (s) => s.style.type === 'handmade'],
  ['New lines', 'Satin line', 'line', (s) => s.type === 'satin' && s.width === 5],
  ['New lines', 'Open zigzag', 'line', (s) => s.type === 'satin' && (s.top === 'zigzag' || s.spacing > 1)],
  ['New lines', 'Running stitch', 'line', (s) => s.type === 'run' && s.repeats === 1 && (s.style ?? { type: 'plain' }).type === 'plain'],
];

// ---------------------------------------------------------------- colours

const PAL = 'design.palette';
const colours = (n) => (v) => v.length === n;
/** Two shapes in two threads, nothing selected. */
const twoColours = async (app) => {
  await twoShapes(app);
  await tapAt(app, SECOND);
  await press('stitch', /Red/, '.k-swatch')(app);
  await until('the red shape', async () => (await design(app)).objects[1].thread === 2);
  await nothing(app);
};
const PALETTE = [
  ['a thread\'s name', write(PAL, 'Thread name, Red', 'Rose'), { 'palette.2.name': 'Rose' }, '='],
  ['one thread more', press(PAL, 'Add thread'), { palette: colours(11) }, '='],
  ['one thread less', press(PAL, 'Remove thread White'), { palette: (v) => v.length === 9 && !v.some((t) => t.name === 'White'), 'objects.1.thread': 1 }, '='],
  ['the thread of an object removed', press(PAL, 'Remove thread Black'), { palette: colours(9), 'objects.0.thread': between(0, 8), 'objects.1.thread': 1 }],
  ['the unused threads removed', press(PAL, 'Remove unused threads'), { palette: (v) => v.length === 2 && v[1].name === 'Red', 'objects.1.thread': 1 }, '='],
  ['the colours mixed', press(PAL, 'Shuffle'), { palette: (v, was) => plain(v.map((t) => t.color).sort()) === plain(was.map((t) => t.color).sort()) }, '='],
  ['a chart', choose(PAL, 'Thread chart', /^Brother/), { 'settings.thread_chart': (v) => !!v }, '=', [
    ['all threads from it', press(PAL, /^Match all to/), { palette: (v) => v.length === 10 && v.every((t) => t.code) }, '='],
    ['one thread from it', async (app) => { await press(PAL, 'Nearest chart threads for Red')(app); await app.press(/^/, '.k-match-popover .k-match-row:nth-of-type(2)'); }, { 'palette.2': (t) => !!t.code && t.name !== 'Red' }, '='],
    ['a colour that goes with it', async (app) => { await press(PAL, 'More for Red')(app); await app.press(/^Matching colours/, '.k-prod-menu-item'); await app.press(/^Add/, '.k-prod-harmony-swatch'); }, { palette: colours(11) }, '='],
  ]],
  ['the fabric\'s colour', press(PAL, 'Denim blue'), { 'settings.fabric_color': (v) => /^#/.test(v) }, '='],
  ['a second set of colours', press(PAL, 'Add'), { colorways: (v) => v.length === 1 }, '=', [
    ['its red', write(PAL, 'Thread name, Red', 'Pink'), { 'colorways.0': (v) => JSON.stringify(v).includes('Pink') }, '='],
  ]],
];

// ---------------------------------------------------------------- several objects at once

/** Two fills that differ in thread and density, both selected. */
const twoFills = async (app) => {
  await twoShapes(app);
  await tapAt(app, SECOND);
  await press('stitch', /Red/, '.k-swatch')(app);
  await write('stitch', 'Density (row spacing)', 0.8)(app);
  await until('the two fills', async () => { const [a, b] = (await design(app)).objects; return a.thread === 0 && b.thread === 2 && a.stitch.spacing === 0.4 && b.stitch.spacing === 0.8; });
  await selectAll(app, 2);
};
async function selectAll(app, n) {
  ok(await command(app, 'edit.selectAll'), 'Select all');
  await properties(app);
  await until(`${n} objects selected`, async () => (await words(app, `${P} .k-multi-count`)) === `${n} objects selected`);
}
const both = (key, v) => ({ [`objects.0.${key}`]: v, [`objects.1.${key}`]: v });
const SEVERAL = [
  ['their thread', press('stitch', /Green/, '.k-swatch'), both('thread', 4)],
  ['their density', write('stitch', 'Density (row spacing)', 0.6), both('stitch.spacing', 0.6), '≠'],
  ['their stitch length', slide('stitch', 'Stitch length', 0.1), both('stitch.stitch_length', between(2, 3)), '>'],
  ['their angle', press('stitch', '0°'), both('stitch.angle_deg', 0), '≠'],
  ['their hidden stitching', flip('stitch', 'Remove hidden stitching'), both('remove_overlaps', false)],
  ['no underlay', pick('underlay', 'None'), both('underlay.mode', 'none'), '<'],
  ['pull compensation', write('advanced', 'Pull compensation', 0.8), both('stitch.pull_comp', 0.8), '≠'],
  ['rough edges', flip('effects', 'Rough edge'), both('stitch.rough_edge', (v) => v.amount > 0), '≠'],
  ['no tie-off', flip('locks', 'Tie-off at the end'), both('locks.tie_off', false), '<'],
  ['both in satin', pick('stitch', 'Satin', 'Stitch type'), both('stitch', (s) => s.type === 'satin'), '≠'],
  ['both hidden', header('Hide'), both('visible', false), '<'],
  ['both locked', header('Lock'), both('locked', true), '='],
  ['two more', header('Duplicate'), { objects: (v) => v.length === 4 }, '>'],
  ['both deleted', header('Delete'), { objects: (v) => v.length === 0 }, '<'],
];
/** A button above the groups; an object that was deleted and came back is not selected. */
function header(name) { return async (app) => { if (!(await shown(app, `${P} .k-multi-count`))) await selectAll(app, 2); await app.press(exact(name), `${P} .k-object-top button`); }; }

// ---------------------------------------------------------------- the sewing order

/** Opens the sewing order; a phone shows it instead of the properties. */
async function order(app) {
  const open = async () => (await app.box('.k-sequence-strip'))?.h > 40;
  if (!(await open())) await app.press(/^Sewing order/, '.k-sheetbar button, .k-sequence-toggle');
  await until('the sewing order', open);
}
const card = (n) => `.k-seq-card[data-seq-index="${n}"]`;
/** Six small shapes in the threads 1, 1, 3, 1, 3, 5. */
const six = async (app) => {
  await intoEditor(app);
  for (const [i, thread] of [1, 1, 3, 1, 3, 5].entries()) {
    const [x, y] = [-36 + (i % 3) * 25, i < 3 ? -28 : -4];
    await drawShape(app, i % 2 ? 'ellipse' : 'rect', [x, y], [x + 18, y + 18]);
    // the thread at the tools: for what is selected and for new objects
    if (i > 1) {
      await app.press(/./, '.k-thread-swatch');
      await app.press(new RegExp(`^${thread}\\. `), '.k-swatch-grid .k-swatch');
    }
  }
  equal((await design(app)).objects.map((o) => o.thread), [0, 0, 2, 0, 2, 4], 'the threads chosen at the tools');
  await nothing(app);
  await order(app);
};
/** The objects of before in this order, all else as it was. */
const inOrder = (...to) => ({ objects: (v, was) => plain(v) === plain(to.map((i) => was[i])) });
/** Holds a card and pulls it into the left half of another one, or behind the last one. */
const move = (from, to) => async (app) => {
  await order(app);
  await app.press(/./, card(Math.max(from, to)));
  // the strip may stand further right: both into view
  await app.ev(`document.querySelector('${card(Math.min(from, to))}').scrollIntoView({ block: 'nearest', inline: 'start' })`);
  await sleep(500);
  const [a, b] = [(await app.look(/./, card(from)))[0], (await app.look(/./, card(to)))[0]];
  await app.drag(a.x, a.y, to > from ? b.x + b.w / 2 - 6 : b.x - b.w / 2 + 6, a.y, { hold: 0.6 });
};
/** Holds the first card at the right edge of the strip: the strip runs along under it to the last one. */
async function toTheEnd(app) {
  await order(app);
  const a = await app.reach(/./, card(0));
  const s = await app.box('.k-sequence-strip');
  const edge = s.x + s.w - 12;
  await app.touch('touchStart', [{ x: a.x, y: a.y }]);
  await sleep(600);
  for (let x = a.x; x < edge; x += 15) await app.touch('touchMove', [{ x, y: a.y }]);
  let i = 0;
  await until('the end of the strip', async () => {
    await app.touch('touchMove', [{ x: edge + (i++ % 2), y: a.y }]);
    return app.ev(`(() => { const e = document.querySelector('.k-sequence-strip'); return e.scrollLeft >= e.scrollWidth - e.clientWidth - 2; })()`);
  });
  await app.touch('touchEnd', []);
  await sleep(300);
}
const tapCard = async (app, n) => { await order(app); await app.press(/./, card(n)); await until(`the card ${n + 1} to be selected`, () => shown(app, `${card(n)}.selected`)); };
const after = (n, name) => async (app) => { await tapCard(app, n); await app.press(exact(name), '.k-seq-details [role=radio]'); };
const strip = (re, sel = '.k-sequence button') => async (app) => { await order(app); await app.press(re, sel); };
// objects of one thread are sewn together when nothing lies between them, so not every move changes the stitches
const ORDER = [
  ['a card one place on', move(1, 2), inOrder(0, 2, 1, 3, 4, 5)],
  ['a card one place back', move(3, 2), inOrder(0, 1, 3, 2, 4, 5)],
  ['a card two places back', move(5, 3), inOrder(0, 1, 2, 5, 3, 4)],
  ['a card to the front', move(2, 0), inOrder(2, 0, 1, 3, 4, 5), '≠'],
  ['a colour hidden', strip(/^Hide all Green objects/), { 'objects.5.visible': false }, '<'],
  ['two of a colour locked', strip(/^Lock all Black objects/, '.k-color-block:first-child button'), { 'objects.0.locked': true, 'objects.1.locked': true }, '='],
  ['a card deleted', async (app) => { await tapCard(app, 2); await app.press(/^Delete$/, `${card(2)} button`); }, inOrder(0, 1, 3, 4, 5), '<'],
  ['trim after it', after(1, 'Trim'), { 'objects.1.connector': 'trim' }],
  ['stop after it', after(0, 'Stop'), { 'objects.0.connector': 'stop' }, '≠'],
  ['where it starts', async (app) => { await tapCard(app, 1); await app.press(/^Entry: /, '.k-seq-details button'); }, { 'objects.1.entry': (p) => Number.isFinite(p?.x) }],
  ['gaps sewn over', async (app) => { await strip(/^Gaps/)(app); await writeIn(app, '.k-connect-popover', 10); }, { 'settings.travel_threshold': 10 }],
  ['the order of the taps', async (app) => {
    await strip(/^Tap order/)(app);
    for (const n of [4, 2]) await app.press(/./, card(n));
    await app.press(/^Apply order/, '.k-sequence button');
  }, inOrder(0, 1, 4, 2, 3, 5)],
  ['fewest colour changes', strip(/^Auto-sequence/), { objects: (v) => v.length === 6 && v.map((o) => o.thread).filter((t, i, all) => t !== all[i - 1]).length === 3 }],
];
async function writeIn(app, sel, text) {
  await app.press(/./, `${sel} input:not([type=range])`);
  await until('the field', () => app.typing());
  await app.settle();
  await app.write(text);
  await doneTyping(app);
}

// ---------------------------------------------------------------- the stitch types

/** The names of the settings a group shows, the threads and the type itself left out. */
const settings = (app, group) => app.ev(`[...document.querySelectorAll('${part(group)} :is(input:not([type=range]), select, [role=switch], [role=radiogroup], .k-disclosure-btn)')].map((e) => e.getAttribute('aria-label') || e.textContent.trim()).filter((n) => !/^(Thread|Stitch type)$/.test(n))`);
/** Taps the tile of a type: the settings below must be the ones of that type, and only the groups it has. */
const type = (name, kind, own, groups, inner) => [name, async (app) => {
  await pick('stitch', name, 'Stitch type')(app);
  await until(`the type ${kind}`, async () => (await design(app)).objects[0].stitch.type === kind);
  equal(await settings(app, 'stitch'), own, 'the settings shown');
  equal(await app.ev(`[...document.querySelectorAll('${P} [data-group]')].map((g) => g.dataset.group)`), ['stitch', ...groups, 'locks'], 'the groups shown');
}, { stitch: (s) => s.type === kind }, '≠', inner];
const SATIN_OWN = ['Lean', 'Zig-zag', 'Top', 'Stitch angle', 'Density (stitch spacing)', 'Automatic density', 'Remove hidden stitching'];
const RUN_OWN = ['Stitch length', 'Line look', 'Line style', 'Passes'];
const FILL_OWN = ['Angle', 'Density (row spacing)', 'Stitch length', 'Remove hidden stitching', 'Skip hidden edge runs', 'Patterns and direction'];
const TYPES = [
  type('Satin', 'satin', ['Satin on this shape', ...SATIN_OWN], ['underlay', 'advanced', 'effects'], [
    type('Running stitch', 'run', RUN_OWN, []),
    type('Fill', 'fill', FILL_OWN, ['underlay', 'advanced', 'effects']),
  ]),
  type('Running stitch', 'run', RUN_OWN, []),
];
const LINE_TYPES = [
  type('Satin', 'satin', [...SATIN_OWN.slice(0, 4), 'Width', ...SATIN_OWN.slice(4)], ['underlay', 'advanced', 'effects'], [type('Running stitch', 'run', RUN_OWN, [])]),
];

// ---------------------------------------------------------------- what only the real apps can sew

const UNDERLAY = [
  ['underlay of its own', pick('underlay', 'Custom'), { underlay: (u) => u.mode === 'manual' && u.layers.length > 0 }, null, [
    ['one layer more', press('underlay', 'Add layer'), { 'underlay.layers': (v, was) => v.length === was.length + 1 }, '>'],
    ...[['Edge run', 'edge_run'], ['Zig-zag', 'zig_zag'], ['Double zig-zag', 'double_zig_zag'], ['Tatami', 'tatami']].map(([name, kind]) =>
      [name, choose('underlay', 'Layer type', name), { 'underlay.layers.0.kind': kind }, kind === 'edge_run' ? null : '≠', kind === 'edge_run' ? [
        ['further inside', write('underlay', 'Inset', 3), { 'underlay.layers.0.inset': 3 }, '≠'],
        ['shorter stitches', write('underlay', 'Stitch length', 1), { 'underlay.layers.0.stitch_length': 1 }, '>'],
        ['back to Centre run', choose('underlay', 'Layer type', 'Centre run'), { 'underlay.layers.0.kind': 'center_run' }], // an area has no centre line: the same stitches
      ] : null]),
    ['no layer', press('underlay', 'Remove layer'), { 'underlay.layers': (v, was) => v.length === was.length - 1 }, '<'],
  ]],
];
const APP_SHAPE = [
  type('Contour', 'contour', ['Density (row spacing)', 'Stitch length', 'Spiral (one continuous path)', 'Remove hidden stitching'], ['underlay', 'advanced'], [
    ['no spiral', flip('stitch', 'Spiral (one continuous path)'), { 'stitch.spiral': false }, '≠'],
    ['from the inside out', flip('advanced', 'Sew from outside in'), { 'stitch.inward': false }, '≠'],
    ['density', write('stitch', 'Density (row spacing)', 1), { 'stitch.spacing': 1 }, '<'],
  ]),
  type('Appliqué', 'applique', ['Cover stitch', 'Cover satin width', 'Tack-down width', 'Cutting line first', 'Stop for fabric placement', 'Remove hidden stitching', 'Fabric colour', 'Any colour', ''], ['underlay', 'advanced'], [
    ...[['Blanket', 'blanket'], ['Triple run', 'triple_run'], ['Raw edge', 'none']].map(([name, v]) => [`cover: ${name}`, pick('stitch', name, 'Cover stitch'), { 'stitch.cover': v }, '<']),
    ['wider cover', write('stitch', 'Cover satin width', 6), { 'stitch.cover_width': 6 }, '≠'],
    ['wider tack-down', write('stitch', 'Tack-down width', 3), { 'stitch.tack_down_width': 3 }, '≠'],
    ['a cutting line', flip('stitch', 'Cutting line first'), { 'stitch.cut_line': true }, '>'],
    ['no stop', flip('stitch', 'Stop for fabric placement'), { 'stitch.stops': false }, '≠'],
    ['lighter cover', write('advanced', 'Cover density', 0.8), { 'stitch.cover_spacing': 0.8 }, '<'],
  ]),
  type('Stipple', 'stipple', ['Line spacing', 'Stitch length', 'Line style', 'Remove hidden stitching'], [], [
    ['wider', write('stitch', 'Line spacing', 5), { 'stitch.spacing': 5 }, '<'],
    ['three times', choose('stitch', 'Line style', 'Triple (bean)'), { 'stitch.repeats': 3 }, '>'],
  ]),
  type('Cross-stitch', 'cross', ['Cross size', 'Each arm', 'Remove hidden stitching'], ['advanced'], [
    ['bigger', write('stitch', 'Cross size', 5), { 'stitch.cell': 5 }, '<'],
    ['each arm twice', choose('stitch', 'Each arm', 'Double'), { 'stitch.repeats': 2 }, '>'],
    ['only whole crosses', write('advanced', 'Minimum coverage', 100), { 'stitch.coverage': 1 }],
    ['a grid of its own', flip('advanced', 'Align to the design grid'), { 'stitch.design_grid': false }],
  ]),
  type('Open fill', 'open_fill', ['Pattern', 'Angle', 'Row spacing', 'Stitch length', 'Remove hidden stitching'], ['advanced'], [
    ...['Comb', 'Lines', 'Grid', 'Coil', 'Rings', 'String'].map((name) => [`pattern: ${name}`, pick('stitch', name, 'Pattern'), { 'stitch.pattern': (v) => !!v }, '≠']),
    ['wider', write('stitch', 'Row spacing', 5), { 'stitch.spacing': 5 }, '<'],
    ['travel along the edge', flip('advanced', 'Hide travel along the edge'), { 'stitch.trapunto': true }],
  ]),
  type('Ripple', 'ripple', ['Row spacing', 'Stitch length', 'Spiral (one continuous path)', 'Line style', 'Remove hidden stitching'], [], [
    ['wider', write('stitch', 'Row spacing', 6), { 'stitch.spacing': 6 }, '<'],
    ['a spiral', flip('stitch', 'Spiral (one continuous path)'), { 'stitch.spiral': true }, '≠'],
  ]),
];
const APP_DECOR = [
  type('Motif fill', 'motif_fill', ['Motif size', 'Spacing along the rows', 'Row spacing', 'Row offset', 'Angle', 'Line'], [], [
    ['bigger motifs', write('stitch', 'Motif size', 10), { 'stitch.size': 10 }, '≠'],
    ['rows further apart', write('stitch', 'Row spacing', 14), { 'stitch.spacing_y': 14 }, '<'],
    ['rows not shifted', write('stitch', 'Row offset', 0), { 'stitch.row_offset': 0 }, '≠'],
    ['bold', pick('stitch', 'Triple (bold)', 'Line'), { 'stitch.repeats': 3 }, '>'],
  ]),
  type('Motif run', 'motif_run', ['Motif size', 'Gap between motifs', 'Flip', 'Alternate', 'Line'], [], [
    ['wider gaps', write('stitch', 'Gap between motifs', 6), { 'stitch.spacing': 6 }, '<'],
    ['on the other side', flip('stitch', 'Flip'), { 'stitch.flip': true }, '≠'],
    ['to and fro', flip('stitch', 'Alternate'), { 'stitch.alternate': true }, '≠'],
    ['another motif', async (app) => { await show(app, 'stitch'); await app.press(/^Motif: /, `${part('stitch')} .k-decor-motif-btn`); await app.press(/^Heart$/, '.k-decor-motif-pop [role=radio]'); }, { 'stitch.motif': (v) => /heart/.test(v) }, '≠'],
  ]),
  type('Tartan', 'tartan', ['Stripe 1 thread', 'Width', 'Stripe 2 thread', 'Width', 'Stripe 3 thread', 'Width', 'Mirror the sett', 'Angle', 'Density (each layer)', 'Stitch length', 'Remove hidden stitching'], ['underlay'], [
    ['another thread', press('stitch', /Green/, '[aria-label="Stripe 2 thread"] button'), { 'stitch.sett.1.thread': 4 }],
    ['a stripe more', press('stitch', 'Add stripe'), { 'stitch.sett': (v) => v.length === 4 }],
    ['a stripe less', press('stitch', 'Remove stripe 3'), { 'stitch.sett': (v) => v.length === 2 }],
    ['not mirrored', flip('stitch', 'Mirror the sett'), { 'stitch.mirror': false }, '≠'],
    ['lighter', write('stitch', 'Density (each layer)', 1.5), { 'stitch.spacing': 1.5 }, '<'],
  ]),
  type('Satin', 'satin', ['Satin on this shape', ...SATIN_OWN], ['underlay', 'advanced', 'effects'], [
    ['long stitches split sooner', write('advanced', 'Split satin wider than', 5), { 'stitch.split_width': 5 }, '>'],
    ['split by the machine', flip('advanced', 'Let the machine split long stitches'), { 'stitch.keep_long': true }, null, [
      ['split later', write('advanced', 'Split satin wider than', 11), { 'stitch.split_width': 11 }, '<'],
    ]],
    ['several colours', flip('effects', 'Multicolour'), { 'stitch.lanes': (v) => v.length === 2 }, '≠', [
      ['a third one', press('effects', 'Add lane'), { 'stitch.lanes': (v) => v.length === 3 }, '≠'],
      ['another thread', press('effects', /Green/, '[aria-label="Lane 2 thread"] button'), { 'stitch.lanes.1.thread': 4 }],
    ]],
  ]),
];

// ---------------------------------------------------------------- scenarios of their own

const DESIGN_GROUPS = ['design.general', 'design.machine', 'design.fabric', 'design.backdrop', 'design.newStitch', 'design.decor', 'design.palette', 'design.usage', 'design.units'];

/** Every group by its heading: one tap shows what is in it, the next one hides it. */
async function folds(app, groups, wrong) {
  await properties(app);
  equal(await app.ev(`[...document.querySelectorAll('${P} [data-group]')].map((g) => g.dataset.group)`), groups, 'the groups');
  for (const g of groups) {
    const open = () => app.ev(`document.querySelector('${part(g)} .k-group-toggle').getAttribute('aria-expanded') === 'true' && document.querySelector('${part(g)} .k-group-body')?.offsetHeight > 20`);
    const was = await open();
    for (const now of [!was, was]) {
      await app.press(/^/, `${part(g)} .k-group-toggle`);
      await until('', async () => (await open()) === now, 3000).catch(() => wrong.push(`${g} does not ${now ? 'open' : 'fold'}`));
    }
  }
}
async function everyGroup(app) {
  const wrong = [];
  await twoShapes(app);
  await folds(app, DESIGN_GROUPS, wrong);
  await show(app, 'design.units');
  await tapAt(app, SECOND);
  await until('the settings of the shape', () => shown(app, part('stitch')));
  await folds(app, ['stitch', 'underlay', 'advanced', 'effects', 'locks'], wrong);
  await undo(app);
  await nothing(app);
  await properties(app);
  // what was opened stays open for the next time
  if (!(await app.ev(`document.querySelector('${part('design.units')} .k-group-toggle').getAttribute('aria-expanded') === 'true'`))) wrong.push('design.units has forgotten that it was open');
  report(wrong);
}

async function newObjects(app) {
  const wrong = [];
  await intoEditor(app);
  for (const [list, entry, id, is] of NEW) {
    await choose('design.newStitch', list, entry)(app);
    if (entry === 'Satin line') await write('design.newStitch', 'Satin width', 5)(app);
    if (id === 'line') await drawLine(app, id, [[-30, -20], [30, -20]]); else await drawShape(app, id, [-10, -25], [10, 0]);
    const { stitch } = (await design(app)).objects.at(-1);
    if (!is(stitch)) wrong.push(`${entry}: ${plain(stitch)}`);
    await undo(app);
    await until('the empty hoop', async () => !(await count(app)));
  }
  report(wrong);
}

async function tracing(app) {
  const picture = drawPicture('leaf.png');
  await shape(app);
  await nothing(app);
  if (app.kind === 'browser') await app.send('Page.setInterceptFileChooserDialog', { enabled: true });
  await press('design.backdrop', 'Add tracing image…')(app);
  await give(app, picture);
  const { backdrop } = await until('the picture', async () => { const d = await design(app); return d.backdrop && d; });
  ok(backdrop.visible && backdrop.locked && backdrop.width > 5, `it lies under the design: ${plain(backdrop).slice(0, 200)}`);
  report(await lines(app, PICTURE));
}

async function usage(app) {
  await twoShapes(app);
  await show(app, 'design.usage');
  const cells = () => app.ev(`[...document.querySelectorAll('.k-prod-usage tbody tr td')].map((e) => Number(e.textContent.replace(',', '')))`);
  const [top, bobbin, cones] = await cells();
  ok(top > 1 && bobbin > 0.3 && top > bobbin, `metres of thread ${top} and bobbin ${bobbin}`);
  await choose('design.usage', 'Cone size', /5,?000/)(app);
  await until('fewer cones', async () => (await cells())[2] < cones);
  equal((await cells()).slice(0, 2), [top, bobbin], 'the metres are the same');
  await press('design.usage', 'Shopping list…')(app);
  await until('the shopping list', () => app.has(/Black/, '.k-modal'));
  await app.press(/^Close/, '.k-modal button');

  // units: every number is told in them, the design itself stays
  const size = () => words(app, '.k-stats-grid dd');
  await show(app, 'design.general');
  const before = await design(app);
  const mm = (await size()).match(/[\d.]+/g).map(Number);
  for (const [name, unit, parts] of [['cm', 'cm', 10], ['inch', 'in', 25.4], ['mm', 'mm', 1]]) {
    await pick('design.units', name)(app);
    await until(`the size in ${unit}`, async () => (await size()).endsWith(` ${unit}`));
    const now = (await size()).match(/[\d.]+/g).map(Number);
    ok(now.every((v, i) => Math.abs(v * parts - mm[i]) < parts * 0.06), `${now} ${unit} for ${mm} mm`);
  }
  await pick('design.units', /^inch ⅛/)(app);
  await until('eighths of an inch', async () => /^[^.]+ in$/.test(await size()));
  equal(differ(before, await design(app)), [], 'the design');
}

async function stash(app) {
  await twoShapes(app);
  await press('design.palette', 'My charts')(app);
  const rows = () => app.ev(`[...document.querySelectorAll('.k-prod-browse-list .k-match-name')].map((e) => e.textContent.trim())`);
  await app.choose('.k-modal select[aria-label="Add threads from a chart…"]', /^(?!Add threads)/);
  const many = (await until('the threads of the chart', async () => { const r = await rows(); return r.length && r; })).length;
  for (const word of ['red', 'blue']) {
    await app.press(/^Search by name or code/, '.k-modal input');
    await until('the search field', () => app.typing());
    await app.write(word);
    const found = await until(`only threads with ${word}`, async () => { const r = await rows(); return r.length && r.every((n) => n.toLowerCase().includes(word)) && r; });
    ok(found.length < many, `${found.length} of ${many} threads for "${word}"`);
    await app.press(/^/, '.k-prod-browse-list li:first-child .k-match-row');
  }
  await until('both in My stash', async () => (await shown(app, '.k-prod-stash-item')) === 2);
  await app.press(/^Close/, '.k-modal button');
  // the chart of the threads someone has: all colours of the design come from it
  await choose('design.palette', 'Thread chart', /^My stash/)(app);
  await press('design.palette', /^Match all to/)(app);
  await until('only the two threads', async () => new Set((await design(app)).palette.map((t) => t.name)).size === 2);
  const { palette } = await design(app);
  ok(/red/i.test(palette[2].name) && /blue/i.test(palette[3].name), `Red is ${palette[2].name} now and Royal Blue ${palette[3].name}`);
}

/** What the panel tells about objects that are not alike. */
async function mixed(app) {
  await twoFills(app);
  await show(app, 'stitch');
  const field = (name) => app.ev(`(() => { const e = document.querySelector('${part('stitch')} input:not([type=range])[aria-label="${name}"]'); return [e.value, e.placeholder]; })()`);
  equal(await words(app, `${part('stitch')} .k-thread-name`), 'Different threads', 'the thread');
  equal(await shown(app, `${part('stitch')} .k-swatch.selected`), 0, 'threads that are marked');
  equal(await field('Density (row spacing)'), ['', 'Mixed'], 'the density');
  equal((await field('Stitch length'))[0], '4', 'the stitch length');
  equal(await words(app, `${part('stitch')} [aria-label="Stitch type"] [role=radio][aria-checked=true]`), 'Fill', 'the stitch type');
  // and with a line beside them
  await nothing(app);
  await drawLine(app, 'line', [[-30, 12], [30, 12]]);
  await selectAll(app, 3);
  ok(await app.ev(`document.querySelector('${part('stitch')}').textContent.includes('different stitch types')`), 'it says that the stitch types differ');
  equal(await shown(app, `${part('stitch')} [aria-label="Stitch type"] [role=radio][aria-checked=true]`), 0, 'stitch types that are marked');
  const group = (key, v) => Object.fromEntries([0, 1, 2].map((i) => [`objects.${i}.${key}`, v]));
  report(await lines(app, [
    ['the thread of all three', press('stitch', /Yellow/, '.k-swatch'), group('thread', 5)],
    ['no tie-in for all three', flip('locks', 'Tie-in at the start'), group('locks.tie_in', false), '<'],
    ['all three in running stitch', pick('stitch', 'Running stitch', 'Stitch type'), { ...both('stitch', (s) => s.type === 'run') }, '<'],
  ]));
}

/** A swipe moves the strip and no card; a tap chooses; a long drag moves the strip along. */
async function strips(app) {
  await six(app);
  const before = await design(app);
  const left = () => app.ev(`document.querySelector('.k-sequence-strip').scrollLeft`);
  const s = await app.box('.k-sequence-strip');
  const y = (await app.look(/./, card(0)))[0].y;
  const room = await app.ev(`(() => { const e = document.querySelector('.k-sequence-strip'); return e.scrollWidth - e.clientWidth; })()`);
  if (room > 60) {
    await app.drag(s.x + s.w * 0.8, y, s.x + s.w * 0.2, y);
    const there = await left();
    ok(there > Math.min(room, s.w * 0.5) - 20, `the strip has moved by ${there} px`);
    await app.drag(s.x + s.w * 0.2, y, s.x + s.w * 0.9, y);
    const back = await left();
    ok(back < Math.max(20, there - s.w * 0.6), `and back, from ${there} to ${back} px`);
  }
  equal(differ(before, await design(app)), [], 'the design after the swipes');
  for (const n of [5, 0, 3]) {
    await tapCard(app, n);
    equal(await app.ev(`[...document.querySelectorAll('.k-seq-card')].map((e) => Number(e.classList.contains('selected')))`), [0, 1, 2, 3, 4, 5].map((i) => Number(i === n)), 'the chosen cards');
  }
  // a short touch that slides away is no tap either
  const c = await app.reach(/./, card(3));
  await app.drag(c.x, c.y, c.x, c.y - 60);
  equal(differ(before, await design(app)), [], 'the design');
  // on iOS a finger can only be moved in one go
  if (app.kind !== 'ios') report(await lines(app, [['a card past the edge to the end', toTheEnd, inOrder(1, 2, 3, 4, 5, 0)]]));
}

/** A tap on a colour shows it alone, the next one shows all. */
async function oneColour(app) {
  await six(app);
  const before = await design(app);
  await app.press(/Red/, '.k-color-block-head');
  await until('only red', async () => (await shown(app, '.k-color-block.k-arr-dimmed')) === 3);
  await app.press(/Red/, '.k-color-block-head');
  await until('all colours', async () => !(await shown(app, '.k-arr-dimmed')));
  equal(differ(before, await design(app)), [], 'the design');
}
/** What the header offers for the chosen card must be there to see, not a sliver between the other buttons. */
async function headroom(app) {
  await six(app);
  await tapCard(app, 3);
  const { w } = await app.box('.k-seq-details');
  ok(w > 150, `"After this object" has ${Math.round(w)} px`);
  await app.press(/Red/, '.k-color-block-head');
  await app.press(/^Show all$/, '.k-arr-solo-chip button');
  await until('all colours', async () => !(await shown(app, '.k-arr-dimmed')));
}

/** Group, fold, hide, lock, move and ungroup objects in the strip. */
async function grouped(app) {
  await twoShapes(app);
  await drawShape(app, 'rect', [-30, 5], [-10, 20]);
  await nothing(app);
  ok(await command(app, 'edit.selectAll'), 'Select all');
  ok(await command(app, 'arrange.group'), 'Group');
  await order(app);
  await until('the group', () => shown(app, '.k-seq-group'));
  const group = (re) => (a) => a.press(re, '.k-seq-group-head button');
  const flag = (key, v) => Object.fromEntries([0, 1, 2].map((i) => [`objects.${i}.${key}`, v]));
  report(await lines(app, [
    ['the group hidden', group(/^Hide /), flag('visible', false), '<'],
    ['the group locked', group(/^Lock /), flag('locked', true), '='],
  ]));
  await group(/^Collapse /)(app);
  await until('one card for the group', async () => (await shown(app, '.k-seq-card')) === 1);
  await group(/^Expand /)(app);
  await until('three cards', async () => (await shown(app, '.k-seq-card')) === 3);
  await nothing(app);
  await app.press(/^Group/, '.k-seq-group-name');
  await until('all three chosen', async () => (await shown(app, '.k-seq-card.selected')) === 3);
  ok(await command(app, 'arrange.ungroup'), 'Ungroup');
  await until('no group', async () => !(await shown(app, '.k-seq-group')));
}

/** The panel is full of sliders: a finger that scrolls it lands on them all the time. */
async function scrollOver(app) {
  await shape(app);
  await show(app, 'stitch');
  const before = plain(await design(app));
  const at = (name) => app.ev(`(() => { const e = [...document.querySelectorAll('${P} input[type=range]')].find((e) => e.getAttribute('aria-label') === '${name}'), r = e.getBoundingClientRect(); return { y: r.y, value: e.value, field: e.closest('.k-field').querySelector('.k-number input').value }; })()`);
  for (const [what, sel] of [['slider', `${P} input[type=range]`], ['name', `${P} label.scrub`]]) for (const dx of [0, 6]) {
    const { x, y, h } = await app.reach(/^Stitch length$/, sel);
    const was = await at('Stitch length');
    const height = await app.ev('innerHeight');
    const by = y > height * 0.75 ? -90 : 90; // to where there is room
    await app.drag(x, y, x + dx, y + by, { steps: 12 });
    await sleep(900);
    const is = await at('Stitch length');
    equal({ value: is.value, field: is.field }, { value: was.value, field: was.field }, `shown after a scroll that began on the ${what}`);
    ok(plain(await design(app)) === before, `the design is the same after a scroll that began on the ${what}`);
  }
}

/** A finger covers about 45 px and hits things of 30 px with care. */
async function sizes(app) {
  const small = new Map();
  const look = async (where, sel) => {
    for (const e of await app.look(/^/, sel)) if (e.w && Math.min(e.w, e.h) < 29.5) small.set(`${where}: ${e.name.replace(/\d+\. .*/, 'a thread').slice(0, 60)}`, `${Math.round(e.w)}×${Math.round(e.h)} px`);
  };
  const controls = ':is(button, select, input:not([type=range]), [role=radio], [role=slider])';
  await six(app);
  await app.press(/./, card(0));
  await look('sewing order', `.k-sequence ${controls}`);
  await properties(app);
  // (not the points of the gradient: small on the curve, but their place and spacing can be typed below it)
  for (const g of ['stitch', 'underlay', 'advanced', 'effects', 'locks']) await show(app, g);
  await look('object', `${P} ${controls}`);
  await nothing(app);
  await properties(app);
  for (const g of DESIGN_GROUPS) await show(app, g);
  await look('design', `${P} ${controls}`);
  report([...small].map(([name, size]) => `${name} is ${size}`));
}

export default [
  { name: 'Panel: every group opens and folds', run: everyGroup },
  { name: 'Panel: name, eye, lock, style and buttons of an object', run: table(shape, [HEAD]) },
  { name: 'Panel: every setting of a fill', run: table(shape, [FILL, LOCKS]) },
  { name: 'Panel: every setting of a satin shape', run: table(asSatin(narrow), [SATIN, BORDER, EFFECTS('Side A')]) },
  { name: 'Panel: every setting of a line', run: table(line, [RUN]) },
  { name: 'Panel: every setting of a satin line', run: table(asSatin(line), [WIDTH]) },
  { name: 'Panel: every setting of a text', run: table(text, [TEXT]) },
  { name: 'Panel: the stitch types of a shape', on: ['browser'], run: table(shape, [TYPES]) },
  { name: 'Panel: the stitch types of a line', on: ['browser'], run: table(line, [LINE_TYPES]) },
  { name: 'Panel: the settings of the design', run: table(twoShapes, [DESIGN]) },
  { name: 'Panel: jumps and trims', upright: true, run: table(twoLines, [GAPS]) },
  { name: 'Panel: what new objects are sewn in', run: newObjects },
  { name: 'Panel: the tracing image', start: { files: [drawPicture('leaf.png')] }, run: tracing },
  { name: 'Panel: thread usage and units', run: usage },
  { name: 'Panel: threads and colours', run: table(twoColours, [PALETTE]) },
  { name: 'Panel: threads from a chart into My stash and the design', run: stash },
  { name: 'Panel: several objects at once', run: table(twoFills, [SEVERAL]) },
  { name: 'Panel: objects that are not alike', run: mixed },
  { name: 'Sewing order: every control', run: table(six, [ORDER]) },
  { name: 'Sewing order: a swipe, a tap, a long drag', run: strips },
  { name: 'Sewing order: one colour alone', run: oneColour },
  { name: 'Sewing order: a group', run: grouped },
  { name: 'Panel: underlay and stitch types of the apps', on: ['android', 'ios'], run: table(shape, [UNDERLAY, APP_SHAPE]) },
  { name: 'Panel: motifs, tartan and satin in several colours', on: ['android', 'ios'], run: table(shape, [APP_DECOR]) },
  { name: 'Panel: no setting of a satin rectangle is without effect', upright: true, broken: 'lean and zig-zag Even change nothing (kasnak-stitch/src/satin.rs)', run: table(asSatin(async (app) => { await intoEditor(app); await drawShape(app, 'rect', [-4, -25], [4, 15]); }), [[
    ['lean', write('stitch', 'Lean', 15), { 'stitch.lean_deg': 15 }, '≠'],
    ['zig-zag even', pick('stitch', 'Even', 'Zig-zag'), { 'stitch.zigzag': 'even' }, '≠'],
  ]]) },
  { name: 'Panel: letters sewn as Fill are filled', upright: true, broken: 'the embroidery fonts sew Fill like Satin (kasnak-text/src/fonts/sew.rs)', run: table(text, [[['letters in fill', choose('text', 'Letters sewn as', 'Fill'), { 'shape.glyph_stitch': 'fill' }, '≠']]]) },
  { name: 'Panel: a finger that scrolls over a slider or a name changes nothing', run: scrollOver },
  { name: 'Sewing order: its header has room for the chosen card', run: headroom },
  { name: 'Panel: nothing is too small for a finger', upright: true, run: sizes },
];
