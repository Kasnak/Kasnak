// Every window of the app, the settings, the start, machine and hoop, menus under a held finger, the sewing preview,
// Final look and the checks. What the files hold is proved in files.mjs; here it is what a finger can do in a window.
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { equal, ok, sleep, until } from '../page.mjs';
import { drawPicture } from '../pictures.mjs';
import { command, design, draw, emptySpot, fileNamed, intoEditor, stitches } from '../steps.mjs';

// ---------------------------------------------------------------- test data

const folder = mkdtempSync(join(tmpdir(), 'kasnak-windows-'));
process.on('exit', () => rmSync(folder, { recursive: true, force: true }));
const put = (name, text) => { writeFileSync(join(folder, name), text); return join(folder, name); };
const PICTURE = drawPicture('leaf.png');
const DRAWING = put('square.svg', '<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="40mm" viewBox="0 0 40 40"><rect width="40" height="40" fill="#1144aa"/></svg>');
const WILCOM = put('rose.emb', 'only the name of this file counts. '.repeat(40));

// ---------------------------------------------------------------- reading the page

const words = (app, sel) => app.ev(`(document.querySelector(${JSON.stringify(sel)})?.textContent ?? '').replace(/\\s+/g, ' ').trim()`);
const count = (app, sel) => app.ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
const title = (app) => words(app, '.k-modal-title');
const objects = async (app) => (await design(app)).objects;
const onPhone = (app) => app.ev(`!!document.querySelector('[data-phone]')`);
/** Changes when a file with this ending is saved. */
async function saved(app, ending) {
  if (app.kind === 'browser') return app.ev(`savedFiles.filter((f) => f.name.endsWith('${ending}')).length`);
  const file = await app.savedFile(ending);
  return file && `${file.name}, ${file.bytes.length} bytes`;
}
const between = (value, [from, to], what) => ok(value >= from && value <= to, `${what}: ${value} between ${from} and ${to}`);

// ---------------------------------------------------------------- small steps

/** An entry of the main menu. */
const menu = (group, entry) => async (app) => {
  await app.press(/^(Main )?menu$/i);
  await app.press(new RegExp(`^${group}`), '[role=menuitem]');
  await app.press(entry, '[role=menuitem]');
};
const by = (id) => async (app) => ok(await command(app, id), `${id} is switched on`);
const button = (re) => (app) => app.press(re, '.k-modal button');
/** Gives the app the file it asked for. A device has it already, from `start.files`. */
async function give(app, path) {
  if (app.kind !== 'browser') return app.pickFile(fileNamed(path));
  const { result } = await until('the question for a file', async () => {
    const r = await app.send('Runtime.evaluate', { expression: `document.querySelector('body > input[type=file]')` });
    return r.result.objectId && r;
  });
  await app.send('DOM.setFileInputFiles', { files: [path], objectId: result.objectId });
}
/** To the empty hoop, with a browser that leaves the choice of a file to `give`. */
async function start(app) {
  if (app.kind === 'browser') await app.send('Page.setInterceptFileChooserDialog', { enabled: true });
  await intoEditor(app);
}
async function shut(app) {
  for (let i = 0; i < 3 && (await count(app, '.k-modal, .k-palette')); i++) {
    if (await count(app, '.k-modal-close')) await app.press(/^Close$/, '.k-modal-close');
    else await app.key('Escape');
    await sleep(300);
  }
}
/** Runs a table of checks; all failures are told together. */
async function each(app, table, check = (run) => run(app)) {
  const wrong = [];
  for (const [name, entry] of Object.entries(table)) {
    try { await check(entry, name); } catch (e) {
      wrong.push(`${name}: ${e.message}`);
      await app.shot(`${app.shots}-${name.replace(/\W+/g, '-')}.png`).catch(() => {});
      await shut(app).catch(() => {});
    }
  }
  if (wrong.length) throw new Error(`${wrong.length} of ${Object.keys(table).length}:\n  - ${wrong.join('\n  - ')}`);
}

// ---------------------------------------------------------------- the windows

/**
 * Runs in the page: what is wrong with a window for a finger. Scrolls only what a finger can scroll (`reach` of page.mjs
 * also moves boxes that a finger cannot).
 */
const LOOK = `(sel, least) => {
  const box = [...document.querySelectorAll(sel)].at(-1);
  const top = visualViewport.offsetTop, bottom = Math.min(innerHeight, top + visualViewport.height);
  const r = box.getBoundingClientRect(), bad = [];
  if (r.left < -1 || r.top < top - 1 || r.right > innerWidth + 1 || r.bottom > bottom + 1) bad.push('the window is not wholly on the screen: ' + [r.left, r.top, r.right, r.bottom].map(Math.round));
  const middle = (e) => { const b = e.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; };
  const scrolls = (e, way) => /auto|scroll/.test(getComputedStyle(e)[way]);
  const lost = [], small = [];
  // (the input for a colour is larger than the round place it lies in)
  for (const e of box.querySelectorAll('button, a, input:not([type=color]), select, textarea, [role=slider], [role=option]')) {
    if (!e.checkVisibility({ visibilityProperty: true })) continue;
    for (let p = e.parentElement; p; p = p.parentElement) {
      const b = p.getBoundingClientRect(), [x, y] = middle(e);
      if (scrolls(p, 'overflowY')) p.scrollTop += y - (b.y + b.height / 2);
      if (scrolls(p, 'overflowX')) p.scrollLeft += x - (b.x + b.width / 2);
    }
    const whole = e.closest('label') ?? e, name = (e.getAttribute('aria-label') || whole.innerText || e.value || e.id || e.className).trim().replace(/\\s+/g, ' ').slice(0, 40);
    const at = document.elementFromPoint(...middle(e)), b = whole.getBoundingClientRect();
    if (!at || !(e.contains(at) || at.closest('label')?.contains(e))) lost.push(name);
    if (Math.min(b.width, b.height) < least) small.push(name + ' ' + Math.round(b.width) + '×' + Math.round(b.height));
  }
  if (lost.length) bad.push(lost.length + ' out of reach: ' + lost.slice(0, 8).join(', '));
  if (small.length) bad.push(small.length + ' too small: ' + small.slice(0, 8).join(', '));
  return bad;
}`;
const faults = (app, sel = '.k-modal', least = 0) => app.ev(`(${LOOK})(${JSON.stringify(sel)}, ${least})`);

/** A picture on the clipboard of the browser. */
async function copyPicture(app) {
  await app.send('Browser.grantPermissions', { permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'] });
  await app.ev(`(async () => {
    const c = Object.assign(document.createElement('canvas'), { width: 80, height: 60 });
    c.getContext('2d').fillRect(10, 10, 40, 40);
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': await new Promise((r) => c.toBlob(r)) })]);
  })()`);
}

/**
 * All windows by the names COVERAGE.md has for them: export, exportPng, about, svgImport, settings, unsaved, recovery,
 * welcome, commandPalette, shortcuts, emb, imageDrop, finalLook, production and library. Each: its title, and the way
 * there. `recovery` comes only when the app starts and has its own scenario. The design is one shape, never saved.
 */
const WINDOWS = {
  export: ['Export machine file', (app) => app.press(/^Export$/, '.k-topbar button')],
  exportPng: ['Export PNG picture', menu('File', /^Export PNG picture/)],
  about: ['About Kasnak', async (app) => { await menu('Help', /^Settings/)(app); await button(/^About Kasnak$/)(app); }],
  settings: ['Settings', menu('Help', /^Settings/)],
  welcome: ['How would you like to start?', menu('Help', /^Welcome/)],
  shortcuts: ['Keyboard shortcuts', menu('Help', /^Keyboard shortcuts/)],
  'shortcuts to change': ['Keyboard shortcuts', async (app) => { await menu('Help', /^Settings/)(app); await button(/^Customise/)(app); }],
  commandPalette: [null, menu('Help', /^Command palette/)],
  finalLook: ['Final look', (app) => app.press(/^Final look$/, '.k-topbar button')],
  unsaved: ['Save changes?', menu('File', /^Close tab/)],
  svgImport: ['Import SVG', async (app) => { await menu('File', /^Import SVG/)(app); await give(app, DRAWING); }],
  emb: [/rose\.emb/, async (app) => { await menu('File', /^Open/)(app); await give(app, WILCOM); }],
  // an app may read the clipboard only after a question of the system, so this one is for the browser
  imageDrop: ['Use this image', async (app) => { await copyPicture(app); await by('edit.pasteImage')(app); }, 'browser'],
  'production: papers': ['Print / PDF', menu('File', /^Print/)],
  'production: outlines': ['Export outlines', menu('File', /^Export outlines/)],
  'production: exports so far': ['Recent exports', menu('File', /^Recent exports/)],
  'production: threads to buy': ['Thread shopping list', by('file.shoppingList')],
  'production: my charts': ['Thread charts', by('edit.threadCharts')],
  'production: other charts': ['Thread charts', by('edit.convertCharts')],
  'library: a template': ['Save as template', menu('File', /^Save as template/)],
  'library: how files are read': ['Opening machine files', by('file.importOptions')],
};
const here = (app) => Object.fromEntries(Object.entries(WINDOWS).filter(([, w]) => !w[2] || w[2] === app.kind));
async function opened(app, [name, way]) {
  await way(app);
  await until(`the window ${name ?? 'of commands'}`, async () => (name ? (name.test ? name.test(await title(app)) : (await title(app)) === name) : count(app, '.k-palette')), 8000);
  await sleep(400);
}

/**
 * What must be the same after Cancel, X and a tap beside a window, and different after its button. Each: the window, what
 * a person changes in it, the button, and what it did: the ending of the file it `saves`, or a value that is another one.
 */
const ANSWERS = {
  // one file: a device asks for the place of each
  export: { edit: async (app) => { for (const f of [/^\.dst/, /^\.vp3/]) await app.press(f, '.k-modal label'); }, go: /^Export/, saves: '.dst' },
  exportPng: { edit: (app) => number(app, 'Width', 700), go: /^Export PNG$/, saves: '.png' },
  svgImport: { edit: (app) => number(app, 'Width', 30), go: /^Import$/, done: async (app) => (await objects(app)).length },
  imageDrop: { go: /^Use as tracing image$/, done: async (app) => !!(await design(app)).backdrop },
  'production: papers': { edit: async (app) => { await app.press(/^/, '#k-report-notes'); await app.type('Sew it twice'); }, go: /^Save PDF/, saves: '.pdf' },
  'production: outlines': { edit: (app) => app.press(/^DXF$/, '.k-modal [role=radio]'), go: /^Save DXF/, saves: '.dxf' },
  'library: a template': { edit: (app) => rewrite(app, '.k-modal input', 'Badge'), go: /^Save template$/, done: async (app) => { await opened(app, WINDOWS.welcome); const n = await count(app, '.k-lib-tpl'); await shut(app); return n; } },
  'library: how files are read': { edit: (app) => app.press(/^Merge colour/, '.k-modal [role=switch]'), go: /^Save$/, done: async (app) => { await opened(app, WINDOWS['library: how files are read']); const on = await app.ev(`document.querySelector('.k-modal [role=switch]').getAttribute('aria-checked')`); await shut(app); return on; } },
};

// ---------------------------------------------------------------- fields

async function rewrite(app, sel, text) {
  await app.press(/^/, sel);
  await app.write(text);
}
/** A field with a number, by the start of its name. */
async function number(app, name, value) {
  await app.press(new RegExp(`^${name}`), '[role=spinbutton]');
  await app.write(String(value));
  await app.key('Enter');
}
/** Puts the on-screen keyboard away, the field keeps its text. */
async function noKeyboard(app) { await app.ev('document.activeElement.blur()'); await app.settle(); await sleep(400); }
const radio = (re) => (app) => app.press(re, '.k-modal [role=radio]');
const toggle = (re) => (app) => app.press(re, '.k-modal [role=switch]');

/** The windows with a field to type in, and that field. */
const FIELDS = {
  export: '.k-modal input:not([type=checkbox])',
  exportPng: '[role=spinbutton]',
  svgImport: '[role=spinbutton]',
  shortcuts: '.k-keys-search input',
  commandPalette: '.k-palette-search input',
  'production: papers': '#k-report-notes',
  'production: threads to buy': '[role=spinbutton]',
  'production: other charts': '.k-prod-convert input',
  'library: how files are read': '[role=spinbutton]',
  'library: a template': '.k-modal input',
};
/** Opens a window and puts the finger in its field; the keyboard comes. */
async function typeIn(app, id, field) {
  await opened(app, WINDOWS[id]);
  if (!(await app.typing())) await app.press(/^/, field);
  await until('the field to take text', () => app.typing());
  await app.settle();
}

// ---------------------------------------------------------------- the settings

/** The lines of the grid on the canvas: millimetres from one to the next, and every how many one is stronger. */
const grid = (app) => app.ev(`(() => {
  const at = (c) => [...(document.querySelector(c)?.getAttribute('d') ?? '').matchAll(/M([\\d.]+) 0V/g)].map((m) => Number(m[1]));
  const strong = at('.k-grid-major'), all = [...at('.k-grid-minor'), ...strong].sort((a, b) => a - b);
  const step = (l) => (l.at(-1) - l[0]) / (l.length - 1), zoom = parseFloat(document.querySelector('.k-zoom-value').textContent) / 100;
  return Math.round(step(all) / (96 / 25.4) / zoom * 2) / 2 + ' mm, every ' + Math.round(step(strong) / step(all));
})()`);
/** The height of an entry of the main menu at the normal size of the interface. */
async function entry(app) {
  await app.press(/^(Main )?menu$/i);
  const high = await until('the menu', () => app.box('.k-menu-item'));
  await app.press(/^(Main )?menu$/i);
  await until('the menu to close', async () => !(await count(app, '.k-menu')));
  const size = await app.ev(`Number(document.documentElement.style.getPropertyValue('--k-ui-scale')) || 1`);
  return high.h / size >= 43 ? 'large' : 'normal';
}
/** Each: a tap for another choice, a tap back, what it changes outside of the window, and that before and after. */
const SETTINGS = {
  Theme: [radio(/^Dark$/), radio(/^Light$/), (app) => app.ev(`/\\d+/.exec(getComputedStyle(document.querySelector('.k-topbar')).backgroundColor)[0] < 80 ? 'dark' : 'light'`), 'light', 'dark'],
  'Interface size': [radio(/^125 %/), radio(/^100 %/), (app) => app.ev(`Number(getComputedStyle(document.querySelector('.k-topbar')).zoom)`), 1, 1.25],
  'Large touch targets': [toggle(/^Large touch/), toggle(/^Large touch/), entry, 'large', 'normal'],
  Grid: [async (app) => { await toggle(/^Automatic spacing/)(app); await number(app, 'Spacing', 4); await number(app, 'Major line every', 3); }, toggle(/^Automatic spacing/), grid, /^(?!4 mm, every 3)/, '4 mm, every 3'],
  'Lengths in': [radio(/^inch$/), radio(/^mm$/), async (app) => (await words(app, '.s-size')).split(' ').at(-1), 'mm', 'in'],
  'Quick actions above the selection': [toggle(/^Quick actions/), toggle(/^Quick actions/), async (app) => { await by('edit.selectAll')(app); return (await count(app, '.k-selbar .k-selbar-chip')) > 0; }, true, false],
};
const isNow = (app, see, expected) => until(`${expected}`, async () => {
  const now = await see(app);
  if (expected.test ? expected.test(now) : now === expected) return true;
  throw new Error(`it is ${now}`);
}, 5000);
/** (`choose` looks for the same words afterwards, and here the list changes its language too.) */
async function language(app, name) {
  const list = await app.reach(/^/, '.k-modal select');
  const entry = await app.ev(`[...document.querySelector('.k-modal select').options].find((o) => o.text.startsWith('${name}')).text`);
  await app.tap(list.x, list.y);
  await app.pickEntry('.k-modal select', entry);
}
async function inSettings(app, does) {
  await opened(app, WINDOWS.settings);
  await does(app);
  await shut(app);
}
/** A new start; the phone apps ask whether they shall go on with the unsaved design. */
async function again(app) {
  await sleep(2500); // unsaved work is kept within two seconds
  await app.again();
  if (app.kind !== 'browser') await button(/^Restore$/)(app);
  await until('the design to come back', async () => (await objects(app)).length > 0);
  await sleep(500);
}

// ---------------------------------------------------------------- templates, machine, hoop, fabric

/** Everything a template is made of, and about how many stitches. */
const TEMPLATES = {
  'Your Name': { objects: ['Name text satin Navy', 'Star path fill Gold'], stitches: [1700, 2300], size: [96, 42] },
  'Heart with border': { objects: ['Heart path fill Rose', 'Heart border path satin Wine'], stitches: [5000, 6800], size: [74, 71] },
  'Star patch': { objects: ['Patch path fill Navy', 'Star path fill Yellow', 'Patch edge path satin Gold'], stitches: [8300, 10800], size: [84, 84] },
};
const parts = ({ objects: all, palette }) => all.map((o) => `${o.name} ${o.shape.type} ${o.stitch.type} ${palette[o.thread].name}`);
async function fromTemplate(app, name) {
  await app.press(/^Start from a template/);
  await app.press(new RegExp(`^${name}`), '.k-template-card');
  await until('the template', async () => (await objects(app)).length > 1);
}
const size = async (app) => (await words(app, '.s-size')).match(/[\d.]+/g).map(Number);
const settings = async (app) => (await design(app)).settings;
/** On a phone the panels lie under the canvas; the buttons of the bar below open and close them. */
async function sheet(app, name, open) {
  if (!(await onPhone(app))) return;
  if (open !== (await app.ev(`[...document.querySelectorAll('.k-sheetbar button')].find((b) => ${name}.test(b.innerText.trim())).getAttribute('aria-expanded') === 'true'`))) await app.press(name, '.k-sheetbar button');
  await sleep(400);
}
/** The panel for the whole design, with one of its groups open. */
async function panel(app, group) {
  await by('edit.deselect')(app).catch(() => {}); // it is switched off when nothing is selected
  await sheet(app, /^Properties/, true);
  const head = `[data-group="design.${group}"] .k-group-toggle`;
  if ((await app.ev(`document.querySelector(${JSON.stringify(head)}).getAttribute('aria-expanded')`)) !== 'true') await app.press(/./, head);
  await sleep(300);
}
const problems = async (app) => Number((await app.ev(`document.querySelector('.k-status-warnings').getAttribute('aria-label')`)).match(/\d+/)[0]);
const listOfProblems = async (app) => { await app.press(/./, '.k-status-warnings'); await until('the list', () => app.has(/./, '.k-warnings-popover')); };

// ---------------------------------------------------------------- a held finger

/**
 * A finger that rests on a place and lifts. A headless browser sends a click when the finger lifts, however long it was
 * there, and that click closes the menu again; no phone does. Android tells the page of a long press (contextmenu) and
 * an iPhone does not: there the menu opens by the app's own clock.
 */
async function hold(app, x, y, { as = 'Android' } = {}) {
  if (app.hold) await app.hold(x, y, 1);
  else if (app.kind !== 'browser') await app.drag(x, y, x, y, { hold: 1, steps: 1 });
  else {
    await app.ev(`addEventListener('touchend', (e) => e.preventDefault(), { capture: true, once: true, passive: false })`);
    await app.touch('touchStart', [{ x, y }]);
    await sleep(500);
    if (as === 'Android') await app.ev(`void document.elementFromPoint(${x}, ${y}).dispatchEvent(new PointerEvent('contextmenu', { bubbles: true, cancelable: true, composed: true, clientX: ${x}, clientY: ${y}, pointerType: 'touch' }))`);
    await sleep(500);
    await app.touch('touchEnd', []);
  }
  await sleep(500);
}
const middleOf = async (app, sel) => { const b = await app.box(sel); return [b.x + b.w / 2, b.y + b.h / 2]; };
const inMenu = (re) => (app) => app.press(re, '[role=menuitem]');
const entries = (app) => app.ev(`[...document.querySelectorAll('[role=menu]')].at(-1)?.innerText.split('\\n').map((l) => l.trim()).filter((l) => /^[A-Z].{3}/.test(l) && !/^(Ctrl|Shift|Alt)/.test(l)) ?? []`);
const tabs = (app) => app.ev(`[...document.querySelectorAll('.k-tab')].map((t) => (t.querySelector('.k-tab-title')?.textContent ?? '') + (t.matches('.active') ? ' (here)' : ''))`);

// ---------------------------------------------------------------- the sewing preview and Final look

/** A button of the player; its rows can be longer than the screen and slide under the X. */
async function player(app, re) {
  await app.ev(`[...document.querySelectorAll('.k-sim-panel button')].find((b) => ${re}.test((b.getAttribute('aria-label') || b.innerText).trim()))?.scrollIntoView({ block: 'nearest', inline: 'center' })`);
  await app.press(re, '.k-sim-panel button');
}
const needle = (app) => app.ev(`Number(document.querySelector('.k-sim-scrubber').getAttribute('aria-valuenow'))`);
const sewing = (app) => app.ev(`['.k-sim-thread', '.k-sim-object'].map((s) => document.querySelector(s)?.textContent.trim()).join(' ')`);
/** Taps or drags the bar of the player; the places are parts of its length. */
async function scrub(app, from, to = from) {
  const b = await app.box('.k-sim-scrubber'), at = (p) => b.x + b.w * p, y = b.y + b.h / 2;
  if (from === to) await app.tap(at(to), y); else await app.drag(at(from), y, at(to), y);
}
/** What a place shows, as a picture to compare; a device is too slow for it and leaves it out. */
async function picture(app, sel) {
  if (app.kind !== 'browser') return Math.random();
  const b = await app.box(sel);
  return (await app.send('Page.captureScreenshot', { format: 'png', clip: { x: b.x, y: b.y, width: b.w, height: b.h * 0.75, scale: 0.5 } })).data;
}
const LOOK_AT = '.k-preview-canvas';
const zoomOf = async (app) => Number((await words(app, '.k-final-zoom-value')).replace(/\D/g, ''));
const scene = (re) => (app) => app.press(re, '.k-final-scene');
/** The width of the picture saved last; `savedFile` cannot carry the megabytes of a large one out of the browser. */
const width = async (app) => {
  const four = app.kind === 'browser' ? await app.ev('savedFiles.at(-1).bytes.slice(16, 20)') : (await app.savedFile('.png')).bytes.subarray(16, 20);
  return Buffer.from(four).readUInt32BE();
};
/** The colour of a place of a PNG, by the browser's own reader. */
const pixel = (app, bytes, x, y) => app.ev(`(async () => {
  const b = await createImageBitmap(new Blob([Uint8Array.from(atob('${bytes.toString('base64')}'), (c) => c.charCodeAt(0))]));
  const c = new OffscreenCanvas(1, 1).getContext('2d');
  c.drawImage(b, -b.width * ${x}, -b.height * ${y});
  return [...c.getImageData(0, 0, 1, 1).data].slice(0, 3);
})()`);

export default [
  // -------------------------------------------------------------- windows, both ways up
  {
    name: 'Windows: each one opens by finger, lies whole on the screen, all of it can be reached, and X closes it',
    start: { files: [DRAWING, WILCOM] },
    async run(app) {
      await start(app);
      await draw(app);
      const before = await design(app);
      await each(app, here(app), async (w) => {
        await opened(app, w);
        await noKeyboard(app); // some open with it; the next scenario is about it
        equal(await faults(app, w[0] ? '.k-modal' : '.k-palette'), [], 'for a finger');
        if (w[0]) await app.press(/^Close$/, '.k-modal-close');
        else await app.key('Escape');
        await until('the window to close', async () => !(await count(app, '.k-modal, .k-palette')), 4000);
        equal(await design(app), before, 'the design after it');
      });
    },
  },
  {
    name: 'Windows: the open keyboard covers neither the field nor the buttons',
    start: { files: [DRAWING] },
    async run(app) {
      await start(app);
      await draw(app);
      await each(app, FIELDS, async (field, id) => {
        await typeIn(app, id, field);
        ok((await app.look(/^/, field)).some((f) => f.ok), 'the field is in sight');
        equal(await faults(app, WINDOWS[id][0] ? '.k-modal' : '.k-palette'), [], 'for a finger');
        await shut(app);
      });
    },
  },
  {
    name: 'Windows: Cancel, X and a tap beside change nothing, the button does',
    upright: true,
    start: { files: [DRAWING] },
    async run(app) {
      await start(app);
      await draw(app);
      const beside = async () => {
        await noKeyboard(app); // a window fills the little screen that is left above it
        const b = await app.box('.k-modal');
        ok(b.y > 4 || b.x > 4, 'there is a place beside the window');
        // close to it: at the top of the screen is the clock, which takes the tap
        if (b.y > 4) await app.tap(b.x + b.w / 2, b.y - Math.min(12, b.y / 2)); else await app.tap(b.x / 2, b.y + b.h / 2);
      };
      const ways = { Cancel: button(/^Cancel$/), X: (a) => a.press(/^Close$/, '.k-modal-close'), 'a tap beside': beside };
      const table = Object.fromEntries(Object.entries(ANSWERS).filter(([id]) => here(app)[id]));
      await each(app, table, async ({ edit = () => {}, go, saves, done = (a) => saved(a, saves) }, id) => {
        const before = await done(app);
        for (const [way, leave] of Object.entries(ways)) {
          await opened(app, WINDOWS[id]);
          await edit(app);
          await leave(app);
          await until(`the window to close by ${way}`, async () => !(await count(app, '.k-modal')), 4000);
        }
        equal(await done(app), before, `after ${Object.keys(ways).join(', ')}`);
        await opened(app, WINDOWS[id]);
        await edit(app);
        await button(go)(app);
        if (saves) await app.confirmSave();
        await until('its effect', async () => JSON.stringify(await done(app)) !== JSON.stringify(before), 8000);
        await until('the window to close', async () => !(await count(app, '.k-modal')), 4000);
      });
    },
  },
  {
    name: 'Windows: unsaved work of a closed app, one of two designs back',
    on: ['browser'], // journeys.mjs has Restore and Discard on the devices
    async run(app) {
      await start(app);
      await draw(app);
      await by('file.newTab')(app);
      await draw(app, 'tool.ellipse');
      await sleep(2500);
      await app.ev('sessionStorage.clear()'); // a page that was only loaded again goes on without asking
      await app.again();
      await until('the question', async () => (await title(app)) === 'Restore unsaved work?'); // the window `recovery`
      equal(await faults(app), [], 'for a finger');
      equal(await count(app, '.k-recovery-list input:checked'), 2, 'designs offered');
      await app.press(/./, '.k-recovery-list li:first-child label');
      await button(/^Restore 1$/)(app);
      await until('one design', async () => (await objects(app)).length === 1);
      equal(await count(app, '.k-tab'), 1, 'open designs');
      await sleep(2500);
      await app.ev('sessionStorage.clear()');
      await app.again();
      await until('the question again', async () => (await title(app)) === 'Restore unsaved work?');
      equal(await count(app, '.k-recovery-list input'), 0, 'a list: only one design is left');
      await button(/^Discard$/)(app);
      await app.again();
      await sleep(1500);
      equal([await title(app), (await objects(app)).length], ['', 0], 'nothing asks and nothing is left');
    },
  },
  {
    // no phone or tablet app has an assistant (engine.ts: ai is null), so nothing may lead to aiProviders and aiConsent
    name: 'Windows: nothing leads to the windows of the AI assistant',
    upright: true,
    async run(app) {
      await start(app);
      await draw(app);
      equal((await app.look(/\bAI\b|assistant/i, '.kasnak-app button')).map((b) => b.name), [], 'buttons');
      await opened(app, WINDOWS.settings);
      ok(!/AI provider|assistant/i.test(await app.text('.k-modal-body')), 'the settings do not speak of it');
      await shut(app);
      for (const id of ['view.ai', 'edit.suggestPalette', 'edit.aiImprove']) equal(await command(app, id), false, `${id} in the list of commands`);
    },
  },

  // -------------------------------------------------------------- the settings
  {
    name: 'Settings: each one changes what it says, stays after a new start, and can be set back',
    upright: true,
    async run(app) {
      await start(app);
      await draw(app);
      await each(app, SETTINGS, async ([on, , see, was, is]) => {
        await isNow(app, see, was);
        await inSettings(app, on);
        await isNow(app, see, is);
      });
      await again(app);
      await each(app, SETTINGS, async ([, , see, , is]) => isNow(app, see, is));
      await each(app, SETTINGS, async ([, off, see, was]) => {
        await inSettings(app, off);
        await isNow(app, see, was);
      });
    },
  },
  {
    name: 'Settings: another language stays, and English comes back',
    upright: true,
    async run(app) {
      await start(app);
      await opened(app, WINDOWS.settings);
      await language(app, 'Deutsch');
      await until('German words', async () => (await title(app)) === 'Einstellungen');
      await app.press(/./, '.k-modal-close');
      await app.again();
      await app.press(/./, '.k-hamburger, .k-menu-btn, .k-logo-menu');
      await app.press(/^Hilfe/, '[role=menuitem]');
      await app.press(/^Einstellungen/, '[role=menuitem]');
      await language(app, 'English');
      await until('English words', async () => (await title(app)) === 'Settings');
    },
  },
  {
    name: 'Settings: changed shortcuts and pinned commands are counted, kept and cleared',
    upright: true,
    async run(app) {
      await start(app);
      const counts = async () => [/(\d*)Quick strip/, /Quick strip(\d+)/].map((re, i, _, text = app.said) => Number(re.exec(text)?.[1] || 0));
      const read = async () => { app.said = (await words(app, '.k-modal-body')).replace(/\s/g, '').replace('Quickstrip', 'Quick strip'); return counts(); };
      await opened(app, WINDOWS['shortcuts to change']);
      await app.press(/^Remove the shortcuts of New$/);
      await app.press(/^Pin to the quick strip$/, '.k-keys-row button');
      await app.press(/^Pin to the quick strip$/, '.k-keys-row button');
      await shut(app);
      await inSettings(app, async () => equal(await read(), [1, 2], 'changed shortcuts and pinned commands'));
      await app.again();
      await inSettings(app, async () => {
        equal(await read(), [1, 2], 'after a new start');
        await button(/^Remove all$/)(app);
        await until('no pinned commands', async () => (await read())[1] === 0);
        await button(/^Customise/)(app);
        await button(/^Reset all/)(app);
      });
      await inSettings(app, async () => equal(await read(), [0, 0], 'at the end'));
    },
  },
  {
    name: 'Settings: the style changes the look of the app',
    upright: true,
    async run(app) {
      await start(app);
      if (await onPhone(app)) return 'a phone always has the guided style';
      const look = () => app.ev(`document.querySelector('.kasnak-app').dataset.uiStyle + (document.querySelector('.k-menubar-trigger') ? ', menus in a row' : document.querySelector('.k-logo-menu') ? ', menu behind the name' : ', menu button') + (document.querySelector('.k-gtab') ? ', groups of tools' : '')`);
      const seen = [];
      for (const style of [/^Canvas first/, /^Studio/, /^Guided/]) {
        await inSettings(app, radio(style));
        seen.push(await look());
        await app.again();
        equal(await look(), seen.at(-1), 'the look after a new start');
      }
      equal(new Set(seen).size, 3, `different looks (${seen.join(' / ')})`);
    },
  },

  // -------------------------------------------------------------- the start
  {
    name: 'Start: a machine found by its name, then a template',
    async run(app) {
      await until('the first screen', () => app.has(/^Skip$/, '.k-modal-footer button'), 30000);
      equal(await faults(app), [], 'the first screen for a finger');
      equal((await app.look(/^Next$/, '.k-modal-footer button'))[0].disabled, true, 'Next waits for an answer');
      await button(/^Find my machine/)(app);
      await rewrite(app, '.k-machine-browser input', 'memory craft 230');
      await app.press(/^Memory Craft 230E/, '.k-machine-list .k-option');
      await until('its card', () => app.has(/230E/, '.k-machine-card[aria-checked=true]').then((there) => there || app.ev(`!!document.querySelector('.k-machine-card[aria-checked=true]')?.innerText.includes('230E')`)));
      await button(/^Next$/)(app);
      await until('the second question', async () => (await title(app)) === 'How would you like to start?');
      equal(await faults(app), [], 'the second screen for a finger');
      await button(/^Back$/)(app);
      ok(await app.ev(`document.querySelector('.k-machine-card[aria-checked=true]').innerText.includes('230E')`), 'the machine is kept on the way back');
      await button(/^Next$/)(app);
      await app.press(/^Star patch/, '.k-template-card');
      await until('the template', async () => (await objects(app)).length === 3);
      equal((await settings(app)).machine, 'janome-memory-craft-230e', 'the machine of the design');
      if (await app.has(/^Not now$/)) await app.press(/^Not now$/);
      await opened(app, WINDOWS.export);
      ok(await app.ev(`[...document.querySelectorAll('.k-modal label')].some((l) => l.innerText.includes('.jef') && l.innerText.includes('Your machine') && l.querySelector('input').checked)`), 'its format is chosen for the export');
    },
  },
  {
    name: 'Start: every way through the first screen',
    upright: true,
    async run(app) {
      const next = button(/^Next$/), card = (re) => (a) => a.press(re, '.k-machine-card'), empty = (a) => a.press(/^Empty design/, '.k-template-card');
      const WAYS = {
        Skip: [[button(/^Skip$/)], 'generic-vp3'],
        X: [[(a) => a.press(/^Close$/, '.k-modal-close')], 'generic-vp3'],
        'I do not know': [[card(/^I don’t know/), next, empty], 'generic-pes'],
        'a multi-needle machine': [[card(/^Multi-needle/), next, empty], 'generic-dst'],
        'a machine, then X': [[card(/^Janome/), next, (a) => a.press(/^Close$/, '.k-modal-close')], 'generic-jef'],
      };
      await each(app, WAYS, async ([steps, machine]) => {
        await app.start();
        await until('the first screen', () => app.has(/^Skip$/, '.k-modal-footer button'), 30000);
        for (const step of steps) await step(app);
        await until('the window to go', async () => !(await count(app, '.k-modal')));
        const d = await design(app);
        equal([d.settings.machine, d.objects.length], [machine, 0], 'the machine and the objects');
        await app.again();
        await sleep(1000);
        equal([await title(app), (await settings(app)).machine], ['', machine], 'the next start asks nothing and keeps the machine');
      });
    },
  },
  {
    name: 'Start: the card on the empty hoop leads where it says',
    upright: true,
    async run(app) {
      const CARD = {
        'Add text': async () => { await until('the text box', () => app.typing()); await app.settle(); await app.type('Ada'); await app.press(/^Done$/); await until('my text', async () => (await objects(app)).map((o) => o.shape.text).join() === 'Ada'); },
        'Draw a shape': async () => { const c = await app.box('.k-canvas'); await app.drag(c.x + c.w * 0.3, c.y + c.h * 0.3, c.x + c.w * 0.6, c.y + c.h * 0.5); await until('a rectangle', async () => (await objects(app)).length === 1); between((await size(app))[0], [30, 45], 'its width in mm'); },
        ...(app.kind === 'browser'
          ? { 'Trace an image': async () => { await give(app, PICTURE); await until('the picture under the design', async () => !!(await design(app)).backdrop); } }
          : { 'Image to embroidery': async () => until('the panel', () => app.has(/^Image to embroidery/, '.k-fn-title, .k-fn-panel h2, .k-fn-panel h3')) }),
        'Start from a template': async () => until('the templates', async () => (await title(app)) === 'How would you like to start?'),
        Lessons: async () => until('the lessons', () => app.has(/./, '.k-lesson button')),
        Close: async () => {
          await until('the card to go', async () => !(await count(app, '.k-empty')));
          await by('file.newTab')(app);
          ok(await count(app, '.k-empty'), 'the next empty design has it again');
        },
      };
      await each(app, CARD, async (check, name) => {
        await app.start();
        await start(app);
        await app.press(new RegExp(name === 'Lessons' ? 'esson' : `^${name}`), '.k-empty button');
        await check();
      });
    },
  },
  {
    name: 'Start: each template has its parts, colours, size and stitches',
    upright: true,
    async run(app) {
      await each(app, TEMPLATES, async (t, name) => {
        await app.start();
        await start(app);
        await fromTemplate(app, name);
        equal(parts(await design(app)), t.objects, 'its parts');
        await until('its stitches', async () => (await stitches(app)) > 0);
        await sleep(500);
        between(await stitches(app), t.stitches, 'stitches');
        (await size(app)).forEach((mm, i) => between(mm, [t.size[i] - 2, t.size[i] + 2], 'its size in mm'));
      });
    },
  },

  // -------------------------------------------------------------- machine, hoop, fabric, threads
  {
    name: 'Design panel: another machine, hoop, fabric and thread list by finger',
    upright: true,
    async run(app) {
      await start(app);
      await draw(app);
      const sewn = await stitches(app);
      const STEPS = {
        'a machine': async () => {
          await panel(app, 'machine');
          await app.press(/./, '.k-machine-trigger');
          await rewrite(app, '.k-machine-popover input', 'mb-7');
          await app.press(/^MB-7/, '.k-machine-popover .k-option');
          await until('the machine', async () => (await settings(app)).machine === 'janome-mb-7');
          ok(/MB-7/.test(await words(app, '.k-machine-trigger')), 'its name in the panel');
          ok(await app.ev(`[...document.querySelector('#k-hoop').options].some((o) => /M2/.test(o.text))`), 'its hoops in the list');
          ok(/7 needles/.test(await app.text('.k-right')), 'its needles');
        },
        'a hoop': async () => {
          const drawn = () => app.ev(`(() => { const r = document.querySelector('.k-hoop-outline').getBoundingClientRect(); return r.width / r.height; })()`);
          for (const [name, shape] of [['M1', 240 / 200], ['M2', 126 / 110]]) {
            await app.choose('#k-hoop', new RegExp(`^${name}`));
            await until(`the hoop ${name}`, async () => (await settings(app)).hoop === name.toLowerCase());
            await until('its shape on the canvas', async () => Math.abs((await drawn()) - shape) < 0.02);
          }
        },
        'a hoop of my own': async () => {
          await app.press(/^Add hoop$/);
          await rewrite(app, '.k-inline-form input:not([role=spinbutton])', 'Magnetic');
          await number(app, 'Sewing width', 123);
          await number(app, 'Sewing height', 77);
          await app.press(/^Add and use$/);
          await until('the hoop', async () => { const h = (await settings(app)).custom_hoop; return h?.width === 123 && h.height === 77; });
          ok(/123 × 77 mm/.test(await app.text('.k-right')), 'its size in the panel');
        },
        'a fabric': async () => {
          await panel(app, 'fabric');
          const [before, advice] = [(await settings(app)).fabric, await app.text('[data-group="design.fabric"]')];
          await app.choose('#k-fabric', /Towel|Terry/i);
          await until('another fabric', async () => (await settings(app)).fabric !== before);
          await until('other stitches', async () => (await stitches(app)) !== sewn && (await stitches(app)) > 0);
          ok((await app.text('[data-group="design.fabric"]')) !== advice, 'other advice');
        },
        'a thread list': async () => {
          await app.choose('#k-chart', /^Janome JEF/);
          await until('the list', async () => (await settings(app)).thread_chart);
          const before = (await design(app)).palette.map((t) => t.name);
          await app.press(/^Match all to Janome/);
          await until('threads of the list', async () => (await design(app)).palette.every((t) => /Janome/.test(t.brand)));
          ok((await design(app)).palette.some((t, i) => t.name !== before[i]), 'other names');
        },
      };
      await each(app, STEPS);
      await again(app);
      const s = await settings(app);
      equal([s.machine, s.custom_hoop?.width, !!s.thread_chart], ['janome-mb-7', 123, true], 'machine, hoop and thread list after a new start');
      await panel(app, 'machine');
      ok(await app.ev(`[...document.querySelector('#k-hoop').options].some((o) => /Magnetic/.test(o.text))`), 'my hoop is still in the list');
    },
  },
  {
    name: 'Hoop: a design too large says so, and each way out works',
    upright: true,
    async run(app) {
      await start(app);
      await fromTemplate(app, 'Star patch');
      await panel(app, 'machine');
      await app.press(/./, '.k-machine-trigger');
      await app.press(/^Janome \(JEF\)/, '.k-machine-popover .k-option');
      await until('the machine', async () => (await settings(app)).machine === 'generic-jef');
      await app.choose('#k-hoop', /100 × 40/);
      await sheet(app, /^Properties/, false);
      await until('the problem', async () => (await problems(app)) > 0);
      await listOfProblems(app);
      ok(/84.4 × 84.4 mm but hoop .* sews at most 100 × 40 mm/.test(await app.text('.k-warnings-popover')), 'the list says what is wrong');
      await app.press(/^Use a hoop that fits$/, '.k-fix-btn');
      await until('no problem', async () => (await problems(app)) === 0);
      const large = await settings(app);
      equal(large.hoop, 'sq14', 'the smallest hoop that holds it');
      await app.key('Escape');
      await app.press(/^Undo/);
      await until('the small hoop again', async () => (await problems(app)) > 0);
      await opened(app, WINDOWS.export);
      ok(/sews at most 100 × 40 mm/.test(await app.text('.k-modal')), 'the export says it too');
      await app.press(/^Shrink to fit the hoop$/, '.k-modal .k-fix-btn');
      await until('nothing larger than the hoop', async () => !/sews at most/.test(await app.text('.k-modal')));
      await shut(app);
      await until('no problem with the hoop left', async () => (await problems(app)) === 0, 6000);
      const [w, h] = await size(app);
      ok(w <= 100 && h <= 40 && h > 25, `it fits 100 × 40 mm (${w} × ${h})`);
    },
  },

  // -------------------------------------------------------------- a held finger
  {
    name: 'Held finger: the menu of the canvas, on a shape and beside it',
    upright: true,
    async run(app) {
      await start(app);
      await draw(app);
      const c = await app.box('.k-canvas'), shape = [c.x + c.w * 0.45, c.y + c.h * 0.4], spot = await emptySpot(app, '.k-canvas');
      await app.tap(...spot);
      const ON_SHAPE = {
        Duplicate: [2, async () => {}],
        'Hide unselected objects': [2, async () => equal((await objects(app)).filter((o) => o.visible).length, 1, 'shapes in sight')],
        Delete: [1, async () => {}],
      };
      await hold(app, ...shape);
      const offered = await entries(app);
      for (const e of ['Copy', 'Duplicate', 'Delete', 'Group', 'Sewing order']) ok(offered.some((o) => o.startsWith(e)), `${e} is offered for a shape (${offered.join(', ')})`);
      await app.key('Escape');
      await each(app, ON_SHAPE, async ([left, check], name) => {
        await hold(app, ...shape);
        await inMenu(new RegExp(`^${name}`))(app);
        await until(`${left} objects`, async () => (await objects(app)).length === left);
        await check();
        await until('the menu to close', async () => !(await count(app, '[role=menu]')));
      });
      const zoom = () => words(app, '.k-zoom-value');
      const was = await zoom();
      const BESIDE = {
        'Show all objects': async () => until('all shapes', async () => (await objects(app)).every((o) => o.visible)),
        'Actual size': async () => until('100 %', async () => /^100/.test(await zoom())),
        'Zoom to fit': async () => until('the whole hoop', async () => (await zoom()) === was),
        Grid: async () => until('no grid', async () => !(await count(app, '.k-grid-major'))),
        Paste: async () => {},
      };
      await each(app, BESIDE, async (check, name) => {
        await app.tap(...spot);
        if (name === 'Paste') { await hold(app, ...shape); await inMenu(/^Copy(?! stitch)/)(app); await app.tap(...spot); }
        const before = (await objects(app)).length;
        await hold(app, ...spot);
        if (name === 'Show all objects' && !(await app.has(/^Show all objects/, '[role=menuitem]'))) return app.key('Escape'); // nothing is hidden
        await inMenu(new RegExp(`^${name}`))(app);
        await check();
        if (name === 'Paste') await until('one more', async () => (await objects(app)).length === before + 1);
      });
    },
  },
  {
    name: 'Held finger: the menu of a tab, all its entries',
    upright: true,
    async run(app) {
      await start(app);
      await draw(app);
      await by('file.newTab')(app);
      const on = async (name, entry) => {
        const [x, y] = await app.ev(`(() => { const t = [...document.querySelectorAll('.k-tab-main')].find((t) => t.innerText.startsWith(${JSON.stringify(name)}) ); t.scrollIntoView({ inline: 'center' }); const r = t.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
        await sleep(300);
        await hold(app, x, y);
        await inMenu(entry)(app);
      };
      const are = (...expected) => until(`the tabs ${expected.join(', ')}`, async () => { const now = (await tabs(app)).map((t) => t.replace(' (here)', '')); if (JSON.stringify(now) !== JSON.stringify(expected)) throw new Error(`they are ${now.join(', ')}`); return true; }, 6000);
      await are('Untitled design', 'Untitled design 2');
      await on('Untitled design 2', /^Rename/);
      await until('the field for the name', () => app.typing());
      await app.settle();
      await app.write('Rose');
      await app.key('Enter');
      await are('Untitled design', 'Rose');
      await on('Untitled design', /^Duplicate tab/);
      await are('Untitled design', 'Rose', 'Untitled design copy');
      await on('Untitled design', /^Copy whole design to new tab/);
      await until('four tabs', async () => (await tabs(app)).length === 4);
      await on('Rose', /^Close tab/);
      await button(/^Don.t save$/)(app);
      await until('three tabs', async () => { const t = await tabs(app); return t.length === 3 && !t.some((n) => /Rose/.test(n)); });
    },
  },
  {
    name: 'Held finger: cards of the sewing order and colours stay as they are',
    upright: true,
    async run(app) {
      await start(app);
      await fromTemplate(app, 'Star patch');
      await sheet(app, /^Sewing order/, true);
      await until('the cards', async () => (await count(app, '.k-seq-card')) === 3);
      const before = parts(await design(app));
      for (const sel of ['.k-seq-card', '.k-color-block-head']) {
        await hold(app, ...(await middleOf(app, sel)));
        equal(parts(await design(app)), before, `the sewing order after a held ${sel}`);
        equal(await count(app, '.k-dragging, .k-seq-card.dragging'), 0, 'cards still in the hand');
        await app.key('Escape');
      }
      await app.press(/Star$/, '.k-seq-card');
      await until('the tapped card to be chosen', async () => /Star/.test(await words(app, '.k-seq-card.selected')));
    },
  },

  // -------------------------------------------------------------- the sewing preview
  {
    name: 'Sewing preview: play, pause, steps, needle by finger, colours, speed and the end',
    upright: true,
    async run(app) {
      await start(app);
      await fromTemplate(app, 'Star patch');
      const total = await until('its stitches', () => stitches(app));
      await app.press(/^Sew-out$/, '.k-topbar button');
      await until('it to sew by itself', async () => (await needle(app)) > 20);
      await player(app, /^Pause$/);
      const last = await app.ev(`Number(document.querySelector('.k-sim-scrubber').getAttribute('aria-valuemax'))`);
      ok((await app.text('.k-sim-panel')).replaceAll(',', '').includes(`of ${total}`), `it counts the ${total} stitches of the design`);
      const at = async (what, expected) => { const [n, s] = [await needle(app), await sewing(app)]; ok(expected(n, s), `${what}: the needle at ${n} of ${last}, ${s}`); return n; };
      const stopped = await needle(app);
      await sleep(700);
      equal(await needle(app), stopped, 'the needle after Pause');
      let colour2;
      await each(app, {
        'one stitch on and back': async () => {
          await player(app, /^Forward one stitch$/);
          await at('one on', (n) => Math.floor(n) === Math.floor(stopped) + 1);
          await player(app, /^Back one stitch$/);
          await at('one back', (n) => Math.floor(n) === Math.floor(stopped));
        },
        'a tap on the bar': async () => { await scrub(app, 0.5); await at('half', (n) => Math.abs(n / last - 0.5) < 0.02); },
        'a finger along the bar': async () => { await scrub(app, 0.5, 0.2); await at('a fifth', (n) => Math.abs(n / last - 0.2) < 0.03); },
        'the start': async () => { await player(app, /^Go to start$/); await at('the start', (n, s) => n === 0 && /^Navy/.test(s)); },
        colours: async () => {
          await player(app, /^Next colour$/);
          colour2 = await at('the second colour', (n, s) => n > 0 && /^Yellow/.test(s));
          await player(app, /^Next colour$/);
          await at('the third colour', (n, s) => n > colour2 && /^Gold/.test(s));
          await player(app, /^Previous colour$/);
          await at('back to the second', (n) => n === colour2);
        },
        shapes: async () => {
          await player(app, /^Go to start$/);
          await player(app, /^Next object$/);
          await at('the first shape', (n, s) => n < colour2 && /Patch$/.test(s));
          await player(app, /^Next object$/);
          await at('the star', (n, s) => n >= colour2 && /Star$/.test(s));
          await player(app, /^Previous object$/);
          await at('the first shape again', (n) => n < colour2);
        },
        speed: async () => {
          const run = async (speed) => {
            await player(app, /^Go to start$/);
            await player(app, new RegExp(`^${speed}$`));
            const [n, t] = await app.ev(`(async () => {
              const at = () => Number(document.querySelector('.k-sim-scrubber').getAttribute('aria-valuenow'));
              const play = [...document.querySelectorAll('.k-sim-play')][0];
              play.scrollIntoView({ inline: 'center' }); play.click();
              const began = performance.now(); await new Promise((r) => setTimeout(r, 1500));
              const n = at(), t = performance.now() - began; play.click(); return [n, t];
            })()`);
            return (n / t) * 1000;
          };
          const [slow, fast] = [await run('×2'), await run('×50')];
          between(fast / slow, [10, 40], 'times faster (×50 against ×2)');
        },
        'a new thread': async () => {
          await scrub(app, (colour2 / last) - 0.01);
          await player(app, /^×10$/);
          await player(app, /^Play$/);
          await until('the machine to wait for the next thread', () => app.has(/Continue/, '.k-sim-event button'), 20000);
          ok(/Yellow/.test(await words(app, '.k-sim-event')), 'it names the thread');
          const n = await needle(app);
          await app.press(/Continue/, '.k-sim-event button');
          await until('it to sew on', async () => (await needle(app)) > n + 5);
          await player(app, /^Pause$/);
        },
        'the end': async () => {
          await scrub(app, 0.97);
          await player(app, /^×50$/);
          await player(app, /^Play$/);
          await until('the last stitch', async () => (await needle(app)) === last, 20000);
          await until('Play again', () => app.ev(`document.querySelector('.k-sim-play').getAttribute('aria-label') === 'Play'`));
          await player(app, /^Go to start$/);
          await player(app, /^Go to end$/);
          await at('the end', (n) => n === last);
        },
        'the picture follows the needle': async () => {
          const whole = await picture(app, '.k-canvas');
          await scrub(app, 0.3);
          await sleep(500);
          ok((await picture(app, '.k-canvas')) !== whole, 'the canvas shows less thread');
        },
      });
      await player(app, /^Close simulator$/);
      await until('the player to close', async () => !(await count(app, '.k-sim-panel')));
      equal(await stitches(app), total, 'stitches of the design after it');
    },
  },

  // -------------------------------------------------------------- Final look
  {
    name: 'Final look: zoom, all stitches, its picture, the fabric, a T-shirt',
    upright: true,
    async run(app) {
      await start(app);
      await fromTemplate(app, 'Heart with border');
      const open = async () => { await opened(app, WINDOWS.finalLook); await until('the picture', async () => (await zoomOf(app)) > 0); await sleep(800); };
      await open();
      const png = async () => {
        const before = await saved(app, '.png');
        await button(/^Export mock-up PNG$/)(app);
        await app.confirmSave();
        await until('the file', async () => { const now = await saved(app, '.png'); return now && now !== before; }); // nothing: it is still being written
      };
      await each(app, {
        zoom: async () => {
          const fit = await zoomOf(app);
          for (const [name, percent] of [['True size', 100], ['2× close-up', 200], ['4× close-up', 400]]) {
            await button(new RegExp(`^${name}`))(app);
            await until(`${percent} %`, async () => Math.abs((await zoomOf(app)) - percent) < 6);
          }
          const at = await app.box(LOOK_AT), before = await picture(app, LOOK_AT);
          await app.drag(at.x + at.w * 0.6, at.y + at.h * 0.5, at.x + at.w * 0.3, at.y + at.h * 0.4);
          await sleep(500);
          ok((await picture(app, LOOK_AT)) !== before, 'a finger moves the picture');
          await app.pinch(at.x + at.w / 2, at.y + at.h / 2, 100, 50);
          await until('two fingers make it smaller', async () => (await zoomOf(app)) < 300);
          await button(/^Fit$/)(app);
          await until('all of it again', async () => (await zoomOf(app)) === fit);
        },
        'all stitches': async () => {
          const before = await picture(app, LOOK_AT);
          await toggle(/^Show all stitches/)(app);
          await until('another picture', async () => (await picture(app, LOOK_AT)) !== before);
          await toggle(/^Show all stitches/)(app);
        },
        'its picture': async () => {
          await png();
          equal(await width(app), 1600, 'its width');
          const { name } = await app.savedFile('.png');
          ok(/fabric\.png$/.test(name), `the name ${name}`);
          await app.press(/^4000 px$/, '.k-modal [role=radio]');
          await png();
          equal(await width(app), 4000, 'the width of the large one');
          await app.press(/^1600 px$/, '.k-modal [role=radio]');
        },
        'another colour of fabric': async () => {
          await shut(app);
          await menu('View', /^Fabric colour/)(app);
          await app.press(/^Black$/, '[role=menuitemradio]');
          await app.key('Escape');
          await app.key('Escape');
          await open();
          await png();
          const color = await pixel(app, (await app.savedFile('.png')).bytes, 0.02, 0.02);
          ok(Math.max(...color) < 90, `black fabric around the heart (${color})`);
        },
        'a T-shirt': async () => {
          const before = await picture(app, LOOK_AT);
          await scene(/^T-shirt$/)(app);
          await until('a T-shirt', async () => (await picture(app, LOOK_AT)) !== before && /Fits: the design is 7\d/.test(await app.text('.k-modal-body')));
          ok((await zoomOf(app)) < 40, 'the whole shirt is in sight');
        },
      });
    },
  },

  // -------------------------------------------------------------- the checks
  {
    name: 'Checks: go to a problem, repair it, hide it, repair all',
    upright: true,
    async run(app) {
      await start(app);
      // a satin as wide as the shape: too wide for a stitch
      const wide = async (at) => {
        await draw(app, 'tool.rect', at);
        await app.press(/^(Stitch type: )?Fill/, '.k-selbar .k-selbar-chip');
        await app.press(/^Satin/, '[role=menuitemradio]');
        await until('the satin', async () => (await objects(app)).at(-1).stitch.type === 'satin');
      };
      await wide([0.3, 0.4, 0.6, 0.5]);
      await until('the first problem', async () => (await problems(app)) === 1);
      await wide([0.3, 0.55, 0.6, 0.65]);
      await until('two problems', async () => (await problems(app)) === 2);
      const kinds = async () => (await objects(app)).map((o) => o.stitch.type).join(' ');
      const zoom = async () => parseFloat(await words(app, '.k-zoom-value'));
      await by('edit.deselect')(app);
      const far = await zoom();
      await listOfProblems(app);
      equal(await count(app, '.k-issue'), 2, 'entries of the list');
      await app.press(/^Rectangle 1/, '.k-warning-item');
      await until('the bar', () => app.has(/./, '.k-issues-bar button'));
      ok(/1 of 2/.test(await app.text('.k-issues-bar')), 'it tells the first of two');
      await until('the place, closer', async () => (await zoom()) > far * 1.2);
      equal(await count(app, '.k-selbar') + (await count(app, '.k-scale-handle')) > 0, true, 'the shape is chosen');
      await app.press(/^Next/, '.k-issues-bar button');
      await until('the second', async () => /2 of 2/.test(await app.text('.k-issues-bar')));
      await app.press(/^(Leave|Close|Done|Stop)/, '.k-issues-bar button');
      await until('the bar to go', async () => !(await count(app, '.k-issues-bar')));
      await listOfProblems(app);
      await app.press(/^Change to fill$/, '.k-issue:first-child .k-fix-btn');
      await until('one problem left', async () => (await problems(app)) === 1);
      equal((await kinds()).split(' ').sort(), ['fill', 'satin'], 'only one shape is repaired');
      await app.press(/^Hide$/, '.k-issue button');
      await until('no problem in sight', async () => (await problems(app)) === 0);
      equal((await design(app)).hidden_issues?.length, 1, 'what the design keeps of it');
      await app.press(/^Show hidden/, '.k-issues-head button');
      await app.press(/^Unhide$/, '.k-issue button');
      await until('it is back', async () => (await problems(app)) === 1);
      // back to two, so that "all" is more than one
      await app.key('Escape');
      for (let i = 0; i < 4 && (await problems(app)) < 2; i++) { await app.press(/^Undo/); await app.settle(); await sleep(600); }
      equal(await problems(app), 2, 'problems again');
      await listOfProblems(app);
      await app.press(/^Fix all$/, '.k-issues-head button');
      await until('nothing left', async () => (await problems(app)) === 0);
      equal(await kinds(), 'fill fill', 'the stitches of both shapes');
      await app.key('Escape');
      await app.press(/^Undo/);
      await until('one step back', async () => (await problems(app)) === 2);
    },
  },
  // -------------------------------------------------------------- faults of the app, one by one: the reason in `broken` goes when it is repaired
  {
    name: 'Final look: every part can be reached, with a T-shirt too',
    async run(app) {
      await start(app);
      await draw(app);
      await opened(app, WINDOWS.finalLook);
      equal(await faults(app), [], 'on fabric');
      await scene(/^T-shirt$/)(app);
      await sleep(1000);
      equal(await faults(app), [], 'on a T-shirt');
    },
  },
  {
    name: 'Lists: the checks and the machines are not wider than the phone',
    upright: true,
    async run(app) {
      await start(app);
      await fromTemplate(app, 'Heart with border');
      const wide = {
        '.k-warnings-popover': () => listOfProblems(app),
        '.k-machine-popover': async () => { await panel(app, 'machine'); await app.press(/./, '.k-machine-trigger'); },
      };
      await each(app, wide, async (open, sel) => {
        await open();
        await sleep(500);
        const { x, w } = await app.box(sel), screen = await app.ev('innerWidth');
        ok(x >= 0 && x + w <= screen, `it reaches from ${Math.round(x)} to ${Math.round(x + w)} of ${screen}`);
        await app.key('Escape');
      });
    },
  },
  {
    name: 'Windows: every control is large enough for a finger',
    upright: true,
    start: { files: [DRAWING, WILCOM] },
    async run(app) {
      await start(app);
      await draw(app);
      await each(app, here(app), async (w) => {
        await opened(app, w);
        equal(await faults(app, w[0] ? '.k-modal' : '.k-palette', 30), [], 'at least 30 pixels');
        await shut(app);
      });
    },
  },
  {
    name: 'Fault: a pinned command has its button in the app',
    broken: 'no phone shows the strip of pinned commands, nor does a tablet, though a third of its bar is free',
    async run(app) {
      await start(app);
      await opened(app, WINDOWS.commandPalette);
      await noKeyboard(app);
      await app.press(/^Pin to the quick strip$/, '.k-palette button');
      await shut(app);
      ok(await count(app, '.k-quick-item'), 'the button is there');
    },
  },
  {
    name: 'Back: closes the top one first, and leaves the app only with nothing open',
    on: ['browser', 'android'],
    async run(app) {
      // a browser has no Back key of the system: the event that MainActivity.kt sends
      const back = async () => (app.back ? app.back() : (await app.ev(`!dispatchEvent(new Event('kasnak-back', { cancelable: true }))`)) || (await sleep(300), false));
      const closes = async (sel, what) => {
        await until(what, () => count(app, sel));
        ok(await back(), `${what}: Back stays in the app`);
        await until(`${what} to close`, async () => !(await count(app, sel)), 3000);
      };
      await start(app);
      await draw(app); // and it is selected
      await app.press(/^(Main )?menu$/i);
      await closes('[role=menu]', 'the menu');
      if (await count(app, '.k-sheetbar')) { // a phone held upright
        await app.press(/^Properties$/, '.k-sheetbar button');
        await by('help.about')(app);
        await closes('.k-modal', 'the window over the sheet');
        equal(await count(app, '.k-sheetbar [aria-expanded=true]'), 1, 'the sheet is still open');
        await closes('.k-sheetbar [aria-expanded=true]', 'the sheet');
      }
      await by('help.reportProblem')(app);
      await closes('.k-fn-panel', 'the function panel');
      await by('view.simulator')(app);
      await closes('.k-sim-scrubber', 'the sew-out');
      await by('view.trueSize')(app);
      await closes('.k-truesize', 'the true-size card');
      const had = await design(app);
      await closes('.k-outline-selected', 'the selection');
      ok(!(await back()), 'with nothing open Back leaves');
      if (app.front) await app.front();
      equal((await design(app)).objects.length, had.objects.length, 'the design is still there');
    },
  },
  {
    name: 'Held finger: an iPhone opens the menu of the shape under it',
    upright: true,
    on: ['browser', 'ios'],
    async run(app) {
      await start(app);
      await draw(app);
      await by('edit.deselect')(app);
      const c = await app.box('.k-canvas');
      await hold(app, c.x + c.w * 0.45, c.y + c.h * 0.4, { as: 'iPhone' });
      const offered = await entries(app);
      ok(offered.some((o) => o.startsWith('Duplicate')), `Duplicate is offered (${offered.join(', ')})`);
    },
  },
  {
    name: 'Fault: each style in the settings changes the look of a phone too, or is not offered',
    upright: true,
    broken: 'a phone always has the guided style, and three large cards offer others',
    async run(app) {
      await start(app);
      await opened(app, WINDOWS.settings);
      if (!(await count(app, '.k-style-card'))) return;
      const tools = () => app.ev(`document.querySelector('.kasnak-app').innerText.length + document.querySelector('.k-topbar').innerHTML.length`);
      await shut(app);
      const before = await tools();
      await inSettings(app, radio(/^Studio/));
      ok((await tools()) !== before, 'Studio changes something');
    },
  },
];
