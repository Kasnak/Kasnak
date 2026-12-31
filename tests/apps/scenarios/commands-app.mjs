// Every command of the File, View and Help menus, the tools and the element keys: each one run by finger from the
// command palette and judged by its own effect. Drawing with the tools is in tools.mjs.
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { equal, ok, sleep, until } from '../page.mjs';
import { drawPicture } from '../pictures.mjs';
import { command, design, draw, fileNamed, intoEditor, stitches } from '../steps.mjs';

/**
 * Runs the commands of a table one after the other. An entry is its check, or { before, check }: `before(app)` sees the
 * state (or prepares it), the command runs, and `check(app, was, id)` judges its effect. All failures are told together.
 */
async function each(app, table) {
  const wrong = [];
  for (const [id, entry] of Object.entries(table)) {
    const { before, check } = typeof entry === 'function' ? { check: entry } : entry;
    try {
      const was = await before?.(app);
      ok(await command(app, id), 'it is switched on now');
      await check(app, was, id);
    } catch (e) {
      wrong.push(`${id}: ${e.message}`);
      await app.shot(`${app.shots}-${id}.png`).catch(() => {});
      await app.key('Escape');
      await app.key('Escape');
    }
  }
  if (wrong.length) throw new Error(`${wrong.length} commands:\n  - ${wrong.join('\n  - ')}`);
}

// ---------------------------------------------------------------- reading the page

const count = (app, sel) => app.ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
/** The words of the first (or `nth`) element, also of one a phone hides for want of room. */
const words = (app, sel) => app.ev(`(document.querySelector(${JSON.stringify(sel)})?.textContent ?? '').replace(/\\s+/g, ' ').trim()`);
const zoom = async (app) => Number((await words(app, '.k-zoom-value')).replace(/\D/g, ''));
const objects = async (app) => (await design(app)).objects;
/** A phone keeps its panels closed until they are asked for; a tablet starts with them. */
const onPhone = (app) => app.ev(`!!document.querySelector('[data-phone]')`);
const told = (app, re) => until(`the message ${re}`, async () => {
  if (await app.has(re, '.k-toast')) return true;
  throw new Error(`there is ${JSON.stringify((await app.look(/./, '.k-toast')).map((m) => m.name))}, window ${await words(app, '.k-modal-title')}`);
});
/** The middle of the canvas as a picture: only the browser gives it fast enough, on a device it is left out. */
async function canvas(app) {
  if (app.kind !== 'browser') return undefined;
  const c = await app.box('.k-canvas');
  const clip = { x: c.x + c.w * 0.2, y: c.y + c.h * 0.33, width: c.w * 0.6, height: c.h * 0.25, scale: 1 };
  return (await app.send('Page.captureScreenshot', { format: 'png', clip })).data;
}

// ---------------------------------------------------------------- checks many commands share

/** Commands that have another name while they are on. */
const NAME_WHEN_ON = { 'view.hoopTemplate': 'Hide the hoop template grid', 'view.hideUnusedThreads': 'Show unused threads' };
/** Uses a command a second time. */
async function again(app, id) {
  const name = NAME_WHEN_ON[id];
  if (!name) return ok(await command(app, id), 'it is switched on for the second use');
  await app.press(/^(Main )?menu$/i);
  await app.press(/^Help/, '[role=menuitem]');
  await app.press(/^Command palette/, '[role=menuitem]');
  await app.press(/./, '.k-palette-search input');
  await app.type(name);
  await app.press(new RegExp(`^${name}`), `[id="k-cmd-${id}"] .k-menu-label`);
  await sleep(400);
}
/** A switch: everything `state` tells changes with it, and is as before after the second use. */
const toggles = (...state) => {
  const read = async (app) => { const all = []; for (const f of state) all.push(await f(app)); return all; };
  return {
    before: read,
    check: async (app, was, id) => {
      const differs = (now) => now.map((v, i) => v !== was[i] || v === undefined);
      await until('all of its effect', async () => { const d = differs(await read(app)); if (!d.every(Boolean)) throw new Error(`changed: ${d}`); return true; }, 6000);
      await again(app, id);
      await until('the state before it', async () => { const d = differs(await read(app)); if (d.some((x, i) => x && was[i] !== undefined)) throw new Error(`still different: ${d}`); return true; }, 6000);
    },
  };
};

/** What is longer than its window moves under a finger. */
async function scrolls(app, sel) {
  const find = `[...document.querySelectorAll('${sel}, ${sel} *')].find((e) => e.clientHeight > 60 && e.scrollHeight > e.clientHeight + 12 && /auto|scroll/.test(getComputedStyle(e).overflowY))`;
  const box = await app.ev(`(() => { const e = ${find}; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; })()`);
  if (!box) return;
  const at = () => app.ev(`${find}.scrollTop`);
  for (const part of [0.5, 0.1, 0.9]) {
    const from = await at();
    await app.drag(box.x + box.w * part, box.y + box.h * 0.75, box.x + box.w * part, box.y + box.h * 0.25);
    // a tap while it still glides would only stop it
    for (let y = await at(), next; (await sleep(200), (next = await at())) !== y; y = next);
    if ((await at()) > from) return;
  }
  throw new Error(`a finger cannot scroll ${sel}`);
}

/** Inside the screen, moves under a finger, and goes away with its own button. */
async function leave(app, sel, button = /^Close/) {
  const b = await app.box(sel);
  const [w, h] = await app.ev('[innerWidth, innerHeight]');
  ok(b.x >= -3 && b.y >= -3 && b.x + b.w <= w + 3 && b.y + b.h <= h + 3, `${sel} is inside the screen (${JSON.stringify(b)} in ${w} × ${h})`);
  await scrolls(app, sel);
  await app.press(button, `${sel} button`);
  await until(`${sel} to close`, async () => !(await count(app, sel)));
}

/** A window with this title opens and can be used and closed by finger; `inside(app, was)` looks at what is in it. */
const opens = (title, inside) => async (app, was) => {
  await until(`the window "${title}"`, async () => { const t = await words(app, '.k-modal-title'); if (t !== title) throw new Error(`there is "${t}"`); return true; });
  await sleep(300);
  await inside?.(app, was);
  await leave(app, '.k-modal');
};
const contains = (sel, re) => async (app) => until(`${re} in ${sel}`, async () => { const t = await words(app, sel); if (!re.test(t)) throw new Error(`there is "${t.slice(0, 200)}"`); return true; });

/** A headless browser has no window to pick a file: it holds the question until `give` answers it. */
const holdQuestions = (app) => app.kind === 'browser' && app.send('Page.setInterceptFileChooserDialog', { enabled: true });
/** Gives the app the file it asked for. */
async function give(app, path) {
  if (app.kind !== 'browser') return app.pickFile(fileNamed(path));
  const { result } = await until('the question for a file', async () => {
    const r = await app.send('Runtime.evaluate', { expression: `document.querySelector('body > input[type=file]')` });
    return r.result.objectId && r;
  });
  await app.send('DOM.setFileInputFiles', { files: [path], objectId: result.objectId });
  await sleep(500);
}
/** The path of a file the app saved, to open it again (`give`). */
function kept(app, file) {
  const path = `${app.shots}-${file.name}`;
  if (app.kind !== 'browser') return file.name;
  writeFileSync(path, file.bytes);
  return path;
}
const saved = async (app, ending) => { await app.confirmSave(); return until(`the saved ${ending} file`, () => app.savedFile(ending)); };
const sample = (name) => fileURLToPath(new URL(`../../samples/${name}`, import.meta.url));

/** Two shapes side by side in two threads, nothing selected. */
async function twoShapes(app) {
  await draw(app, 'tool.rect', [0.22, 0.34, 0.45, 0.48]);
  await draw(app, 'tool.ellipse', [0.55, 0.34, 0.78, 0.48]);
  await app.press(/./, '.k-thread-swatch');
  await app.press(/^3\./, '.k-palette-popover button');
  await until('the second thread', async () => (await objects(app))[1].thread === 2);
  ok(await command(app, 'tool.select'), 'the select tool');
  ok(await command(app, 'edit.deselect'), 'nothing selected');
}

// ---------------------------------------------------------------- tabs, files and the library

/** The open designs, as "name", "name, here" (the one on the screen), "name, changed". */
const tabs = (app) => app.ev(`[...document.querySelectorAll('.k-tab')].map((t) => [t.querySelector('.k-tab-title').textContent, t.matches('.active') && 'here', t.querySelector('.k-tab-dirty') && 'changed'].filter(Boolean).join(', '))`);
const tabsAre = (...expected) => async (app) => {
  await until(`the tabs ${expected}`, async () => { const t = await tabs(app); if (String(t) !== String(expected)) throw new Error(`there are ${t}`); return true; });
};

const FILES = {
  'file.newTab': async (app) => { await tabsAre('Untitled design, changed', 'Untitled design 2, here')(app); equal((await objects(app)).length, 0, 'objects in the new tab'); },
  'view.prevTab': async (app) => { await tabsAre('Untitled design, here, changed', 'Untitled design 2')(app); equal((await objects(app)).length, 1, 'objects in the first tab'); },
  'view.nextTab': async (app) => { await tabsAre('Untitled design, changed', 'Untitled design 2, here')(app); equal((await objects(app)).length, 0, 'objects in the second tab'); },
  'file.new': async (app) => { await tabsAre('Untitled design, changed', 'Untitled design 2', 'Untitled design 3, here')(app); equal((await objects(app)).length, 0, 'objects in the new design'); },
  'file.save': {
    before: async (app) => { await app.press(/^Untitled design(?! \d)/, '.k-tab-main'); await until('the first design', async () => (await objects(app)).length === 1); },
    async check(app) {
      const { name, bytes } = await saved(app, '.kas');
      equal(name, 'Untitled design.kas', 'the name of the file');
      equal(bytes.toString('latin1', 0, 2), 'PK', 'the start of a .kas file');
      await tabsAre('Untitled design, here', 'Untitled design 2', 'Untitled design 3')(app);
    },
  },
  'file.saveAs': {
    async before(app) {
      const old = (await app.savedFile('.kas')).bytes;
      ok(await command(app, 'edit.duplicate'), 'a second shape');
      await tabsAre('Untitled design, here, changed', 'Untitled design 2', 'Untitled design 3')(app);
      return old;
    },
    async check(app, old) {
      await app.confirmSave();
      app.second = await until('the new file', async () => { const file = await app.savedFile('.kas'); return !file.bytes.equals(old) && file; });
      await until('the mark for changes to go', async () => !(await tabs(app))[0].includes('changed'));
    },
  },
  'file.closeTab': async (app) => {
    await until('the saved tab to close without a question', async () => (await tabs(app)).length === 2);
    // changed work is asked about, and Cancel keeps it
    ok(await command(app, 'edit.addShape'), 'a change');
    ok(await command(app, 'file.closeTab'), 'close again');
    await until('the question', () => app.has(/^Don’t save$/, '.k-modal button'));
    await app.press(/^Close$/, '.k-modal-close');
    equal((await objects(app)).length, 1, 'objects after the question was closed');
    ok(await command(app, 'file.closeTab'), 'close a third time');
    await app.press(/^Don’t save$/, '.k-modal button');
    await until('the changed tab to close', async () => (await objects(app)).length === 0);
  },
  'file.open': async (app) => {
    await give(app, kept(app, app.second));
    await until('the design that was saved', async () => (await objects(app)).length === 2);
    await until('its stitches', async () => (await stitches(app)) > 1000);
  },
};

/** My templates, as the window for new designs shows them. */
const templates = (app) => app.look(/./, '.k-lib-tpl .k-template-title');
const LIBRARY = {
  'file.saveAsTemplate': async (app) => {
    await until('the window', async () => (await words(app, '.k-modal-title')) === 'Save as template');
    await app.press(/./, '.k-modal input');
    await app.write('Badge');
    await app.press(/^Save template$/, '.k-modal button');
    await told(app, /Saved the template “Badge”/);
  },
  'file.newFromTemplate': async (app) => {
    await until('the window for a new design', async () => (await words(app, '.k-modal-title')) === 'How would you like to start?');
    await app.press(/^Badge/, '.k-modal .k-template-card');
    await until('a second tab with the template', async () => (await tabs(app)).length === 2 && (await objects(app)).length === 1);
  },
  'file.backupLibrary': async (app) => {
    app.backup = await saved(app, '.kasbackup');
    equal(app.backup.bytes.toString().includes('kasnak-library'), true, 'the mark of a library file');
  },
  'file.restoreLibrary': {
    // without the template it has something to bring back
    async before(app) {
      ok(await command(app, 'file.newFromTemplate'), 'the window for new designs');
      await app.press(/^Remove the template Badge$/);
      await until('the template to go', async () => !(await templates(app)).length);
      await app.press(/^Close$/, '.k-modal-close');
    },
    async check(app) {
      await give(app, kept(app, app.backup));
      await until('the window', async () => (await words(app, '.k-modal-title')) === 'Restore my Kasnak library');
      await contains('.k-modal-body', /Templates.*1 new/)(app);
      await app.press(/^Merge into my library$/, '.k-modal button');
      await told(app, /^Restored 1 part/);
      ok(await command(app, 'file.newFromTemplate'), 'the window for new designs');
      await until('the template to be back', async () => (await templates(app))[0]?.name === 'Badge');
      await app.press(/^Close$/, '.k-modal-close');
    },
  },
};

const IMPORTS = {
  // the first machine file asks how to read them all
  'file.import': async (app) => {
    await give(app, sample('machine/kasnak-sample.vp3'));
    await until('the question how to read machine files', async () => (await words(app, '.k-modal-title')) === 'Opening machine files');
    await scrolls(app, '.k-modal');
    await app.press(/^Open$/, '.k-modal-footer button');
    await until('the stitches of the file', async () => (await objects(app)).length > 0 && (await stitches(app)) > 100);
  },
  'file.importOptions': opens('Opening machine files', contains('.k-modal-body', /Drop stitches shorter than.*Merge colour blocks/)),
  'file.open': async (app) => {
    await give(app, sample('svg/units_mm.svg'));
    await until('the window for SVG files', async () => (await words(app, '.k-modal-title')) === 'Import SVG');
    await app.press(/^Import$/, '.k-modal-footer button');
    await until('a second tab with the drawing', async () => (await tabs(app)).length === 2 && (await objects(app)).length > 0 && (await stitches(app)) > 0);
  },
  'file.addBackdrop': async (app) => {
    await give(app, app.picture);
    await until('the picture under the design', async () => (await design(app)).backdrop?.visible && (await count(app, '.k-backdrop')) > 0);
    const b = await app.box('.k-backdrop');
    ok(b.w > 100 && b.h > 100, `the picture has a size (${JSON.stringify(b)})`);
  },
};

// ---------------------------------------------------------------- windows for machines, print and pictures

const WINDOWS = {
  'file.exportHistory': opens('Recent exports', contains('.k-modal-body', /Nothing exported yet/)),
  'file.exportSet': async (app) => {
    const { name, bytes } = await saved(app, '.vp3');
    equal(name, 'Untitled design.vp3', 'the name of the file');
    equal(bytes.toString('latin1', 0, 5), '%vsm%', 'the start of a .vp3 file');
  },
  'file.export': opens('Export machine file', contains('.k-modal-body', /\.vp3.*\.dst.*\.pes.*\.jef.*\.exp/)),
  'file.exportPng': opens('Export PNG picture'),
  'file.exportVector': opens('Export outlines', contains('.k-modal-body', /SVG.*DXF/)),
  'file.report': opens('Print / PDF', contains('.k-modal-body', /Worksheet.*Approval sheet/i)),
  'file.shoppingList': opens('Thread shopping list', contains('.k-modal-body', /Black.*Red/)),
  'view.finalLook': opens('Final look'),
  'view.productPreview': opens('Final look', contains('.k-modal-body', /Fits: the design is/)),
  // hoopings: the sheet and one file each
  'file.exportHoopings': {
    before: async (app) => { ok(await command(app, 'arrange.hoopingAuto'), 'a layout of hoopings'); await until('a hooping', async () => (await design(app)).hoopings?.length === 1); },
    check: opens('Export machine file', contains('.k-modal-body', /One file \(1 hooping\).*Untitled design-1\.vp3/)),
  },
  'file.hoopingSheet': opens('Print / PDF', contains('.k-modal-body', /Hooping/)),
};

// ---------------------------------------------------------------- the view

/** What part of the canvas' width or height it takes, whichever is more; not a number when some of it is outside. */
async function fills(app, sel) {
  const [e, c] = [await app.box(sel), await app.box('.k-canvas')];
  const inside = e.x >= c.x - 2 && e.y >= c.y - 2 && e.x + e.w <= c.x + c.w + 2 && e.y + e.h <= c.y + c.h + 2;
  return inside ? Math.max(e.w / c.w, e.h / c.h) : NaN;
}
async function closer(app) {
  for (let i = 0; i < 3; i++) ok(await command(app, 'view.zoomIn'), 'zoom in');
  ok(!((await fills(app, '.k-hoop-frame')) > 0), 'the hoop is larger than the canvas first');
}
const guides = async (app) => (await design(app)).guides?.length ?? 0;
const width = (app) => app.ev(`[...document.querySelectorAll('.k-tool-options input')].find((i) => i.getAttribute('aria-label') === 'W').value`);
/** The width of the selected shape, the unit behind it, and a number on the rulers. */
const inUnit = (unit, value, mark) => async (app) => {
  await until(`a width in ${unit}`, async () => (await words(app, '.k-tool-options')).includes(`W${unit}`));
  ok(value.test(await width(app)), `the width reads ${value}, it is ${await width(app)}`);
  const marks = await app.ev(`[...document.querySelectorAll('.k-ruler-label')].map((e) => e.textContent)`);
  ok(marks.includes(mark), `the rulers show ${mark}: ${marks}`);
};
/** Is the switch `name` on, in the list that opens above `button`? */
const switched = (button, list, name) => async (app) => {
  await app.press(/./, button);
  const on = await until(`the switch ${name}`, () => app.ev(`[...document.querySelectorAll('${list} [role=switch]')].find((e) => e.getAttribute('aria-label') === ${JSON.stringify(name)})?.getAttribute('aria-checked')`));
  await app.press(/./, button);
  await until('the list to close', async () => !(await count(app, list)));
  return on;
};

const rulers = (app) => app.ev(`!!document.querySelector('.k-ruler-label')`);
const ZOOM = {
  'view.zoomIn': { before: zoom, check: (app, was) => until('a larger picture', async () => (await zoom(app)) > was) },
  'view.zoomOut': { before: zoom, check: (app, was) => until('a smaller picture', async () => (await zoom(app)) < was) },
  'view.zoom100': {
    before: async (app) => { ok(await command(app, 'view.zoomIn'), 'zoom in'); ok((await zoom(app)) !== 100, 'another zoom first'); },
    check: (app) => until('100 %', async () => (await zoom(app)) === 100),
  },
  'view.zoomSelection': {
    before: async (app) => { app.earlier = await zoom(app); },
    check: async (app) => {
      await until('a larger picture', async () => (await zoom(app)) > app.earlier);
      await until('the selection to fill a good part of the canvas', async () => (await fills(app, '.k-selection-box')) > 0.35);
    },
  },
  'view.previous': (app) => until('the zoom before', async () => (await zoom(app)) === app.earlier),
  'view.fit': { before: closer, check: (app) => until('the whole hoop', async () => (await fills(app, '.k-hoop-frame')) > 0.6) },
  'view.zoomHoop': { before: closer, check: (app) => until('the hoop as large as it goes', async () => (await fills(app, '.k-hoop-frame')) > 0.7) },
  'view.grid': toggles((app) => app.ev(`!!document.querySelector('.k-grid-major')`)),
  'view.rulers': {
    ...toggles(rulers),
    async check(app, was, id) {
      await toggles(rulers).check(app, was, id);
      // for the units: a tablet starts with them, a phone without
      if (!was[0]) ok(await command(app, id), 'the rulers');
      ok(await command(app, 'edit.selectAll'), 'the shape');
      ok(await command(app, 'view.zoomSelection'), 'close enough for fine marks');
    },
  },
  'view.units.cm': inUnit('cm', /^3\.0/, '1'),
  'view.units.in': inUnit('in', /^1\.1/, '0.5'),
  'view.units.inFrac': inUnit('in', /^1/, '1/2'),
  'view.units.mm': inUnit('mm', /^30/, '10'),
  'view.centreGuides': { before: guides, check: (app, was) => until('two lines through the middle', async () => (await guides(app)) === was + 2) },
  'view.clearGuides': (app) => until('no guides', async () => (await guides(app)) === 0),
  'view.snap': toggles((app) => app.ev(`document.querySelector('.k-snap-btn').matches('.on')`)),
  'view.smartGuides': toggles(switched('.k-snap-btn', '.k-snap-popover', 'Smart guides')),
  'view.trueSize': async (app) => { await until('the panel', () => count(app, '.k-truesize')); await leave(app, '.k-truesize'); },
};

// ---------------------------------------------------------------- what the canvas shows, and the panels

/** How many filters are on, as the button with the eye tells. */
const filters = async (app) => Number(/(\d+)/.exec(await app.ev(`document.querySelector('.k-status-show').getAttribute('aria-label')`))?.[1] ?? 0);
const there = (sel) => (app) => app.ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); return !!e && e.checkVisibility() && e.getBoundingClientRect().height > 0; })()`);

const threadLook = toggles(switched('.k-status-show', '.k-show-popover', 'Thread look'), canvas);
const FILTERS = {
  'view.show.stitches': toggles(filters, canvas),
  'view.show.outlines': toggles(filters, canvas, there('.k-outlines-layer')),
  'view.show.needlePoints': toggles(filters, canvas),
  'view.show.markers': toggles(filters, canvas),
  'view.show.density': toggles(filters, canvas, there('.k-density')),
  'view.jumps': toggles(filters, canvas),
  'view.garment': toggles(canvas, there('.k-garment-layer')),
  'view.hoopTemplate': toggles(there('.k-hooping-template')),
  'view.show.threadLook': {
    ...threadLook,
    // the threads get their round look only when they are large enough
    before: async (app) => { for (let i = 0; i < 3; i++) ok(await command(app, 'view.zoomIn'), 'zoom in'); return threadLook.before(app); },
  },
  'view.showFilters': async (app) => {
    await contains('.k-show-popover', /Stitches.*Outlines.*Needle points.*Density map/)(app);
    await scrolls(app, '.k-show-popover');
    await app.press(/^Show/, '.k-status-show');
    await until('the list to close', async () => !(await count(app, '.k-show-popover')));
  },
};

const height = (sel) => async (app) => Math.round((await app.box(sel))?.h ?? 0);
const PANELS = {
  'view.sequence': toggles(there('.k-sequence .k-seq-card')),
  'view.toggleProperties': toggles(there('.k-properties')),
  'view.toggleFunctionPanel': {
    before: async (app) => { ok(await command(app, 'help.reportProblem'), 'a function'); await until('its panel', () => there('.k-fn-panel')(app)); },
    async check(app, was, id) {
      await until('the panel to hide', async () => !(await there('.k-fn-panel')(app)));
      await again(app, id);
      await until('the panel to come back', () => there('.k-fn-panel')(app));
      await leave(app, '.k-fn-panel');
    },
  },
  'view.history': async (app) => {
    await contains('.k-history', /Rectangle 1.*Ellipse 1/)(app);
    // a tap on the start takes everything back, one on the last step brings it back
    await app.press(/^Start$/, '.k-history-step');
    await until('an empty design', async () => (await objects(app)).length === 0);
    await app.press(/^Add Ellipse 1/, '.k-history-step');
    await until('both shapes', async () => (await objects(app)).length === 2);
    await leave(app, '.k-history');
  },
  'view.uiLarger': { before: height('.k-topbar button'), check: (app, was) => until('larger buttons', async () => (await height('.k-topbar button')(app)) > was) },
  'view.uiSmaller': { before: height('.k-topbar button'), check: (app, was) => until('smaller buttons', async () => (await height('.k-topbar button')(app)) < was) },
  // the buttons of the app itself are always large on a phone; the setting is about the menus and windows
  'view.touch': toggles((app) => menuRow(app)),
};
/** The height of a row in the main menu. */
async function menuRow(app) {
  await app.press(/^(Main )?menu$/i);
  await until('the menu', () => count(app, '.k-menu [role=menuitem]'));
  const h = await height('.k-menu [role=menuitem]')(app);
  await app.key('Escape');
  await until('the menu to close', async () => !(await count(app, '.k-menu')));
  return h;
}

// ---------------------------------------------------------------- threads, versions, notes and checks

const paletteRows = (app) => count(app, '.k-palette-list > *');
const version = (app) => words(app, '.k-prod-cw-chip.on .k-prod-cw-name');
const pins = there('.k-comment-pin');
const THREADS = {
  'view.hideUnusedThreads': {
    before: async (app) => { ok(await command(app, 'view.toggleProperties'), 'the panel'); return until('the list of threads', () => paletteRows(app)); },
    async check(app, was, id) {
      ok(was > 2, 'there were unused ones');
      await until('only the two used threads', async () => (await paletteRows(app)) === 2);
      await again(app, id);
      await until('all threads', async () => (await paletteRows(app)) === was);
    },
  },
  'view.colorway.main': {
    before: async (app) => { ok(await command(app, 'edit.addColorway'), 'a second version of the colours'); await until('it to show', async () => (await version(app)) === 'Colourway 1'); },
    check: (app) => until('the main colours', async () => (await version(app)) === 'Main'),
  },
  'view.colorway.next': (app) => until('the second version', async () => (await version(app)) === 'Colourway 1'),
  'view.colorway.prev': {
    check: async (app) => { await until('the main colours', async () => (await version(app)) === 'Main'); ok(await command(app, 'view.toggleProperties'), 'the panel closes'); },
  },
  'view.soloThread': {
    async before(app) {
      if (await onPhone(app)) ok(await command(app, 'view.sequence'), 'the sewing order');
      await app.press(/./, '.k-seq-card[data-seq-index="0"]');
      return canvas(app);
    },
    async check(app, was) {
      await until('the note about it', async () => /^Showing Black only/.test(await words(app, '.k-arr-solo-chip')) && (await there('.k-arr-solo-chip')(app)));
      if (was) await until('the other thread to fade', async () => (await canvas(app)) !== was);
    },
  },
  'view.soloOff': async (app) => { await until('the note to go', async () => !(await count(app, '.k-arr-solo-chip'))); if (await onPhone(app)) ok(await command(app, 'view.sequence'), 'the sewing order closes'); },
  'tool.comment': async (app) => {
    const c = await app.box('.k-canvas');
    await app.tap(c.x + c.w * 0.5, c.y + c.h * 0.6);
    await until('the box for the words', () => app.typing());
    await app.settle();
    await app.type('Too close');
    await app.press(/^Save$/, '.k-comment-pop button');
    await until('the comment', async () => (await design(app)).comments?.[0]?.text === 'Too close' && (await pins(app)));
  },
  'view.comments': toggles(pins),
  'view.issues': {
    async before(app) {
      await draw(app, 'tool.rect', [0.3, 0.12, 0.6, 0.3]); // half of it beyond the hoop
      await until('something to check', async () => /\d/.test(await words(app, '.k-status-warnings')));
    },
    async check(app) {
      await contains('.k-issues-bar', /1 of \d/)(app);
      ok(await there('.k-issues-bar')(app), 'the bar is on the screen');
      if (/of [2-9]/.test(await words(app, '.k-issues-bar'))) { await app.press(/^Next/, '.k-issues-bar button'); await contains('.k-issues-bar', /2 of \d/)(app); }
      await app.press(/^(Leave|Close|Stop|Done)/, '.k-issues-bar button');
      await until('the bar to go', async () => !(await count(app, '.k-issues-bar')));
    },
  },
  'file.roster': {
    async before(app) {
      ok(await command(app, 'edit.addText'), 'a text');
      await until('the text box', () => app.typing());
      await app.settle();
      await app.press(/^Done$/);
      if (await onPhone(app)) await app.press(/^Properties$/, '.k-sheetbar button');
    },
    check: async (app) => { await contains('.k-fn-title', /Name list/)(app); await leave(app, '.k-fn-panel'); },
  },
};

// ---------------------------------------------------------------- the sewing preview

/** Move the needle: `part` of the whole sewing. */
async function needle(app, part) {
  const b = await app.box('.k-sim-scrubber');
  await app.tap(b.x + b.w * part, b.y + b.h / 2);
}
const pinned = (kind) => (app) => until(`a ${kind} in the design`, async () => (await objects(app)).flatMap((o) => o.pins ?? []).some((p) => p.kind === kind));
const NEEDLE = {
  'view.simulator': async (app) => { await until('the player', () => there('.k-sim-panel')(app)); await needle(app, 0.7); await until('the needle to move', async () => Number(await app.ev(`document.querySelector('.k-sim-scrubber').getAttribute('aria-valuenow')`)) > 100); },
  'view.simTrim': pinned('trim'),
  'view.simStop': pinned('stop'),
  'view.simTieOff': pinned('tie_off'),
  'view.simSplit': async (app) => {
    const inTwo = () => until('the round shape in two', async () => (await objects(app)).length === 3, 4000);
    // at the end of a row, on the edge of the shape, there is nothing to cut off: a little further on
    for (const part of [0.72, 0.735, 0.75]) {
      if (await inTwo().catch(() => false)) break;
      await needle(app, part);
      ok(await command(app, 'view.simSplit'), 'it is switched on further on');
    }
    await inTwo();
    ok(await command(app, 'view.simulator'), 'the player closes');
    await until('the player to go', async () => !(await count(app, '.k-sim-panel')));
  },
};

// ---------------------------------------------------------------- tools

/** The tool that is on, as its button in the tool bar tells, with the name of the button. */
async function toolOn(app) {
  const inBar = await count(app, '.k-gtab');
  if (inBar) await app.press(/./, '.k-gtab.active');
  const on = await until('the pressed button', () => app.ev(`(() => { const b = document.querySelector('.k-tool-btn[data-tool][aria-pressed=true]'); return b && [b.dataset.tool, b.getAttribute('aria-label')]; })()`));
  if (inBar) { await app.press(/./, '.k-gtab.active'); await until('the tools to close', async () => !(await count(app, '.k-gtab-pop'))); }
  return on;
}
const tool = (id, name) => async (app) => equal(await toolOn(app), [id, name], 'the pressed tool');
/** Tools without a button: their row of options has the way out. */
const inOptions = (hint) => async (app) => {
  await contains('.k-tool-hint', hint)(app);
  await app.press(/^Done$/, '.k-tool-options button');
  equal((await toolOn(app))[0], 'select', 'the tool after Done');
};

const DRAWING_TOOLS = {
  'tool.hand': tool('hand', 'Pan (hand)'),
  'tool.select': tool('select', 'Select and move'),
  'tool.nodes': tool('nodes', 'Reshape'),
  'tool.knife': tool('knife', 'Knife'),
  'tool.shapeBuilder': tool('shapeBuilder', 'Shape builder'),
  'tool.measure': tool('measure', 'Measure'),
  'tool.eyedropper': tool('eyedropper', 'Eyedropper'),
  'tool.rect': tool('rect', 'Rectangle'),
  'tool.ellipse': tool('ellipse', 'Ellipse'),
  'tool.ring': tool('ring', 'Ring'),
  'tool.polygon': tool('polygon', 'Polygon'),
  'tool.star': tool('star', 'Star'),
  'tool.text': tool('text', 'Text'),
  'tool.manual': tool('manual', 'Manual stitches'),
  'tool.closedShape': tool('closedShape', 'Closed shape (points)'),
  'tool.hole': tool('hole', 'Fill with holes'),
  'tool.angleLines': tool('angleLines', 'Angle lines'),
};
const LINE_TOOLS = {
  'tool.line': tool('line', 'Line'),
  'tool.freehand': tool('freehand', 'Freehand'),
  'tool.fillBrush': tool('fillBrush', 'Fill brush'),
  'tool.smoothBrush': tool('smoothBrush', 'Smooth brush'),
  'tool.pathEraser': tool('pathEraser', 'Path eraser'),
  'tool.joinBrush': tool('joinBrush', 'Join brush'),
  'tool.satin': tool('satin', 'Satin line'),
  'tool.column': tool('column', 'Satin column (two rails)'),
  'tool.openShape': tool('openShape', 'Open shape (points)'),
  'tool.pen': tool('pen', 'Pen (curves)'),
  'tool.addPoint': tool('pen', 'Add point'),
  'tool.deletePoint': tool('pen', 'Delete point'),
  'tool.convertPoint': tool('pen', 'Convert point'),
  'tool.guideCurves': {
    before: async (app) => { ok(await command(app, 'edit.addShape'), 'a fill'); },
    check: inOptions(/draw a guide curve/),
  },
  'tool.splitLines': inOptions(/draw a split line/),
  'tool.stamp': inOptions(/press its outline/),
};

// ---------------------------------------------------------------- elements on keys

const KEYS = {
  'elements.key1': 'Heart',
  'elements.key2': 'Stars',
  'elements.key3': 'Crown',
  'elements.key4': 'Diamond',
  'elements.key5': 'Shield',
  'elements.key6': 'Flourish',
  'elements.key7': 'Scroll',
  'elements.key8': 'Divider',
  'elements.key9': 'Flower',
  'elements.key0': 'Oval',
};
const inserts = (name) => ({
  before: async (app) => (await objects(app)).length,
  check: (app, was) => until(`the element ${name}, named by Undo`, async () => (await objects(app)).length > was && app.has(new RegExp(`^Undo.*${name}`))),
});

// ---------------------------------------------------------------- only in the real apps

const checked = (app, sel, name) => app.ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].find((e) => e.textContent.trim() === ${JSON.stringify(name)})?.getAttribute('aria-checked')`);
const IN_APPS = {
  'view.realistic': toggles((app) => checked(app, '.k-view-switch [role=radio]', 'Realistic')),
  'file.importImage': async (app) => { await contains('.k-fn-title', /^Image to embroidery$/)(app); await leave(app, '.k-fn-panel'); },
  'tool.applique': tool('applique', 'Appliqué'),
  'file.cutFiles': {
    async before(app) {
      ok(await command(app, 'edit.selectAll'), 'the shape');
      ok(await command(app, 'tool.applique'), 'the tool');
      await app.press(/^Make the selected shape an appliqué$/, '.k-tool-options button');
      await until('an appliqué', async () => (await objects(app))[0].stitch.type === 'applique');
    },
    check: opens('Export outlines', async (app) => equal(await app.ev(`[...document.querySelectorAll('.k-modal [role=radio][aria-checked=true]')].some((e) => e.textContent.includes('Appliqué pieces'))`), true, 'the appliqué pieces are chosen')),
  },
  'tool.region': {
    async before(app) {
      ok(await command(app, 'file.addBackdrop'), 'the picker');
      await give(app, app.picture);
      await until('the picture', async () => (await design(app)).backdrop);
    },
    check: tool('region', 'Digitize region'),
  },
};

// ---------------------------------------------------------------- help

const HELP = {
  'help.palette': async (app) => {
    await until('the palette', () => app.has(/./, '.k-palette-search input'));
    const p = await app.box('.k-palette');
    ok(p.y + p.h < (await app.ev('innerHeight')) - 20, 'there is room beside the palette to close it with a tap');
    await app.tap(p.x + p.w / 2, p.y + p.h + (((await app.ev('innerHeight')) - p.y - p.h) / 2));
    await until('the palette to close', async () => !(await count(app, '.k-palette')));
  },
  'help.shortcuts': opens('Keyboard shortcuts'),
  'help.customiseKeys': opens('Keyboard shortcuts'),
  'help.settings': opens('Settings', contains('.k-modal-body', /Language/)),
  'help.welcome': opens('How would you like to start?', contains('.k-modal-body', /Empty|Blank/)),
  'help.about': opens('About Kasnak', contains('.k-modal-body', /\d+\.\d+\.\d+/)),
  'help.lessons': async (app) => { await until('the lessons', () => there('.k-lesson')(app)); await leave(app, '.k-lesson'); },
  'help.reportProblem': async (app) => { await contains('.k-fn-title', /^Report a problem$/)(app); await leave(app, '.k-fn-panel'); },
  'help.context': async (app) => { await until('the card', () => there('.k-help-card')(app)); await leave(app, '.k-help-card'); },
};
/** The website opens in the system's browser, which only a headless page can stand in for. */
const WEBSITE = {
  'help.website': {
    before: (app) => app.ev(`void (window.open = (url) => { window.opened = String(url); return null; })`),
    check: (app) => until('the address', async () => /^https:\/\/kasnak\.org\/?$/.test(await app.ev('window.opened ?? ""'))),
  },
};

// ---------------------------------------------------------------- the main menu

const MENU = ['File', 'Edit', 'Arrange', 'Shape', 'Decorate', 'View', 'Help'];
/** Opens menus one inside the other and looks at the last: every entry can be scrolled to and stands whole on the screen. */
async function wholeMenu(app, ...path) {
  const name = path.at(-1);
  await app.press(/^(Main )?menu$/i);
  for (const entry of path) await app.press(new RegExp(`^${entry}$`), '.k-menu [role=menuitem]');
  const id = await until(`the menu ${name}`, () => app.ev(`[...document.querySelectorAll('.k-menu [aria-haspopup=menu][aria-expanded=true]')].findLast((e) => e.innerText.trim() === ${JSON.stringify(name)})?.id`));
  const sel = `.k-menu[aria-labelledby="${id}"]`;
  await until('its entries', () => count(app, `${sel} [role^=menuitem]`));
  await sleep(300);
  await scrolls(app, sel);
  const { bad, more, n } = await app.ev(`(() => {
    const menu = document.querySelector('${sel}'), bad = [], more = [];
    const items = [...menu.querySelectorAll('[role^=menuitem]')];
    for (const e of items) {
      const name = e.innerText.trim().replace(/\\s+/g, ' ');
      e.scrollIntoView({ block: 'nearest' });
      const r = e.getBoundingClientRect(), label = e.querySelector('.k-menu-label') ?? e;
      if (r.left < 0 || r.top < 0 || r.right > innerWidth || r.bottom > innerHeight + 1) bad.push(name + ' is outside the screen');
      else if (!e.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2))) bad.push(name + ' is covered');
      if (label.scrollWidth > label.clientWidth + 1) bad.push(name + ' is cut off');
      if (r.height < 36) bad.push(name + ' is ' + Math.round(r.height) + ' px high');
      if (e.querySelector('.k-menu-shortcut')?.checkVisibility() && document.querySelector('[data-phone]')) bad.push(name + ' shows a keyboard shortcut');
      if (e.getAttribute('aria-haspopup') === 'menu') more.push(name);
    }
    return { bad, more, n: items.length };
  })()`);
  ok(n > 3, `${name} has its entries (${n})`);
  for (let i = 0; i < path.length + 1; i++) await app.key('Escape');
  await until('the menu to close', async () => !(await count(app, '.k-menu')));
  return { bad: bad.map((b) => `${name}: ${b}`), more };
}

// ---------------------------------------------------------------- words

/** Words for a mouse or a keyboard that somebody with a phone reads now. */
const KEY_WORDS = /\b(ctrl|shift|alt|esc|enter|space ?bar|hold space|F\d+)\b|⌘/i, MOUSE_WORDS = /\b(click|clicks|mouse|wheel|hover)\b/i;
const deskWords = (app, sel, words) => app.ev(`(() => {
  const wrong = ${words}, out = [];
  for (const root of document.querySelectorAll(${JSON.stringify(sel)})) {
    const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let t = walk.nextNode(); t; t = walk.nextNode()) if (wrong.test(t.data) && !t.parentElement.closest('.k-sr-only') && t.parentElement.checkVisibility({ visibilityProperty: true, opacityProperty: true })) out.push(t.data.trim().slice(0, 80));
  }
  return out;
})()`);

export default [
  {
    name: 'Commands: new, tabs, save, close, open again',
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'edit.addShape'), 'a first shape');
      await holdQuestions(app);
      await each(app, FILES);
    },
  },
  {
    name: 'Commands: templates and the library file',
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'edit.addShape'), 'a shape');
      await holdQuestions(app);
      await each(app, LIBRARY);
    },
  },
  {
    name: 'Commands: import, pictures to trace',
    start: { files: [sample('machine/kasnak-sample.vp3'), sample('svg/units_mm.svg'), drawPicture('kasnak-trace.png')] },
    upright: true,
    async run(app) {
      app.picture = drawPicture('kasnak-trace.png');
      await intoEditor(app);
      await holdQuestions(app);
      await each(app, IMPORTS);
    },
  },
  {
    name: 'Commands: export, print, final look, hoopings',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await twoShapes(app);
      await each(app, WINDOWS);
    },
  },
  {
    name: 'Commands: zoom, rulers, units, guides, snapping',
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'edit.addShape'), 'a shape of 30 mm');
      await each(app, ZOOM);
    },
  },
  {
    name: 'Commands: what the canvas shows',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await twoShapes(app);
      await each(app, FILTERS);
    },
  },
  {
    name: 'Commands: panels, history, size of the interface',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await twoShapes(app);
      await each(app, PANELS);
    },
  },
  {
    name: 'Commands: threads, colourways, comments, checks, name list',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await twoShapes(app);
      await each(app, THREADS);
    },
  },
  {
    name: 'Commands: at the needle of the sewing preview',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await twoShapes(app);
      await each(app, NEEDLE);
    },
  },
  {
    name: 'Commands: tools for shapes, fills and editing',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await each(app, DRAWING_TOOLS);
    },
  },
  {
    name: 'Commands: tools for lines and points',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await each(app, LINE_TOOLS);
    },
  },
  {
    name: 'Commands: elements on keys',
    upright: true,
    async run(app) {
      await intoEditor(app);
      // a key without an element says so and leads to the library
      ok(await command(app, 'elements.key1'), 'the first key');
      await told(app, /No element on/);
      await app.press(/^Open the library$/, '.k-toast button');
      for (const [i, name] of Object.values(KEYS).entries()) {
        await app.press(new RegExp(`^More for ${name}$`));
        await app.press(/^Put on a key$/, '[role=menuitem]');
        await app.press(/./, `.k-menu:has(.k-menu-shortcut) > .k-menu-item:nth-child(${i + 1})`);
        await told(app, new RegExp(`“${name}” is now on`));
      }
      await leave(app, '.k-fn-panel');
      await each(app, Object.fromEntries(Object.entries(KEYS).map(([id, name]) => [id, inserts(name)])));
    },
  },
  {
    name: 'Commands: help, settings, about',
    upright: true,
    async run(app) {
      await intoEditor(app);
      await each(app, { ...HELP, ...(app.kind === 'browser' && WEBSITE) });
    },
  },
  {
    name: 'Main menu: every entry can be reached',
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'edit.addShape'), 'a shape');
      const wrong = [];
      for (const name of MENU) {
        const { bad, more } = await wholeMenu(app, name);
        wrong.push(...bad);
        for (const inner of more) wrong.push(...(await wholeMenu(app, name, inner)).bad);
      }
      if (wrong.length) throw new Error(`${wrong.length} entries:\n  - ${wrong.join('\n  - ')}`);
    },
  },
  {
    name: 'Commands of the apps: realistic thread, pictures to embroidery, appliqué',
    on: ['android', 'ios'],
    start: { files: [drawPicture('kasnak-trace.png')] },
    upright: true,
    async run(app) {
      app.picture = 'kasnak-trace.png';
      await intoEditor(app);
      ok(await command(app, 'edit.addShape'), 'a shape');
      await each(app, IN_APPS);
    },
  },
  {
    name: 'Tabs: a long press opens the menu of a tab, Duplicate copies the design',
    // a headless page gets a click after a long press, which closes the menu again; a real finger does not send one
    on: ['android', 'ios'],
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'edit.addShape'), 'a shape');
      ok(await command(app, 'file.newTab'), 'a second tab'); // a phone shows its tabs from the second on
      await app.press(/^Untitled design(?! \d)/, '.k-tab-main');
      const t = await app.box('.k-tab.active');
      const [x, y] = [t.x + t.w / 3, t.y + t.h / 2];
      await app.drag(x, y, x, y, { hold: 1, steps: 1 });
      await app.press(/^Duplicate tab$/, '[role=menuitem]');
      await until('a third tab with the same shape', async () => (await tabs(app)).length === 3 && (await objects(app)).length === 1);
    },
  },

  // faults of the app, one by one: the reason in `broken` goes when it is repaired
  ...[['a keyboard', KEY_WORDS], ['a mouse', MOUSE_WORDS]].map(([what, words]) => ({
    name: `Commands: no words for ${what}`,
    on: words === KEY_WORDS ? ['browser', 'android'] : undefined, // a simulator reports the Mac's keyboard, and then the app speaks of keys
    upright: true,
    async run(app) {
      await intoEditor(app);
      await twoShapes(app);
      const wrong = [];
      const look = async (where, sel) => { await sleep(300); wrong.push(...(await deskWords(app, sel, words)).map((w) => `${where}: ${w}`)); };
      for (const [id, sel] of [['help.context', '.k-help-card'], ['view.showFilters', '.k-show-popover'], ['elements.key1', '.k-toast'], ['help.settings', '.k-modal'], ['view.sequence', '.k-sequence']]) {
        if (id === 'help.context' && words === KEY_WORDS) continue; // its steps are for a mouse as well: the other scenario
        ok(await command(app, id), id);
        await until(id, () => there(sel)(app));
        await look(id, sel);
        if (id !== 'elements.key1' && id !== 'view.sequence') await app.key('Escape');
      }
      ok(await command(app, 'view.sequence'), 'the sewing order closes');
      await app.press(/^Snapping$/, '.k-snap-btn');
      await look('the list behind Snap', '.k-snap-popover');
      await app.press(/^Snapping$/, '.k-snap-btn');
      await app.press(/./, '.k-thread-swatch');
      await look('the list of threads', '.k-palette-popover');
      await app.key('Escape');
      ok(await command(app, 'tool.comment'), 'a comment');
      const c = await app.box('.k-canvas');
      await app.tap(c.x + c.w * 0.5, c.y + c.h * 0.6);
      await until('the box for the words', () => app.typing());
      await look('tool.comment', '.k-comment-pop');
      if (wrong.length) throw new Error(`${wrong.length} places:\n  - ${wrong.join('\n  - ')}`);
    },
  })),
  {
    name: 'Commands: a message has room for its words',
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'elements.key1'), 'a key without an element');
      await told(app, /No element on/);
      const w = (await app.box('.k-toast-msg')).w;
      ok(w >= 150, `the words are 150 px wide, not ${Math.round(w)}`);
    },
  },
  {
    name: 'Commands: the keys for elements can be told apart',
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'arrange.elements'), 'the library');
      await app.press(/^More for Heart$/);
      await app.press(/^Put on a key$/, '[role=menuitem]');
      const rows = await until('the keys', async () => { const r = await app.look(/./, '.k-menu:has(.k-menu-shortcut) > .k-menu-item'); return r.length > 5 && r; });
      equal(new Set(rows.map((r) => r.name)).size, rows.length, 'different rows');
    },
  },
  {
    name: 'Commands: the size of the selection is in the chosen unit',
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'edit.addShape'), 'a shape');
      ok(await command(app, 'view.units.cm'), 'centimetres');
      await contains('.k-size-label', /^3(\.\d+)? × 3(\.\d+)? cm$/)(app);
    },
  },
  {
    name: 'Commands: split a rectangle anywhere at the needle',
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'edit.addShape'), 'a square');
      ok(await command(app, 'view.simulator'), 'the player');
      const wrong = [];
      for (const part of [0.2, 0.35, 0.65, 0.8]) {
        await needle(app, part);
        ok(await command(app, 'view.simSplit'), 'split');
        const n = await until('an answer', async () => { const n = (await objects(app)).length; return n > 1 ? n : (await app.has(/./, '.k-toast')) && n; });
        if (n < 2) wrong.push(`at ${part * 100} %: ${await words(app, '.k-toast:last-child')}`);
        else { await app.press(/^Undo/); await until('Undo', async () => (await objects(app)).length === 1); }
        while (await app.has(/^(Dismiss|Close)/, '.k-toast button')) await app.press(/^(Dismiss|Close)/, '.k-toast button');
      }
      if (wrong.length) throw new Error(wrong.join(' | '));
    },
  },
  {
    name: 'Commands: the pen again after one of its point tools',
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'tool.convertPoint'), 'a point tool');
      ok(await command(app, 'tool.pen'), 'the pen');
      await tool('pen', 'Pen (curves)')(app);
    },
  },
  {
    name: 'Commands: a function opens over the open properties of a text',
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'edit.addText'), 'a text');
      await until('the text box', () => app.typing());
      await app.settle();
      await app.press(/^Done$/);
      ok(await command(app, 'file.roster'), 'the name list');
      await until('its panel', () => there('.k-fn-panel')(app));
      await leave(app, '.k-fn-panel');
    },
  },
  {
    name: 'Commands: help for a tool lies over the open lessons',
    upright: true,
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'help.lessons'), 'the lessons');
      ok(await command(app, 'help.context'), 'the card');
      await until('the card', () => there('.k-help-card')(app));
      await leave(app, '.k-help-card');
    },
  },
];
