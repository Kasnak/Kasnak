// Every file that goes into the app or comes out of it. What was written is read back here, by readers that share no
// code with the app, and compared with what the app says about the design.
//
// COVERAGE.md knows the windows used here as export, exportPng, svgImport, unsaved, emb, production (papers, outlines,
// recent exports) and library (how machine files are read), and the entries of the File menu as file.open, file.import,
// file.save, file.closeTab, file.export, file.exportPng, file.exportVector, file.exportSet, file.exportHistory and file.report.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { inflateSync } from 'node:zlib';
import { equal, ok, sleep, until } from '../page.mjs';
import { addText, command, design, draw, emptySpot, fileNamed, intoEditor } from '../steps.mjs';

const { decodeDst, decodeExp, decodeJef, decodePes, stats } = createRequire(import.meta.url)('../../qa/lib/stitchio.js');

// ---------------------------------------------------------------- reading files without the app

/** VP3 as docs/formats/vp3.md describes it. */
function decodeVp3(b) {
  let p = 6;
  const text = () => { p += 2 + b.readUInt16BE(p); };
  text(); // producer
  p += 7;
  text();
  p += 25 + 7 + 35; // extents and counts; the hoop
  text();
  p += 24;
  text();
  const cmds = [], colors = [];
  let left = b.readUInt16BE(p);
  for (p += 2; left > 0; left--) {
    const end = p + 7 + b.readUInt32BE(p + 3);
    let [x, y] = [b.readInt32BE(p + 7) / 1000, -b.readInt32BE(p + 11) / 1000];
    colors.push(`#${b.toString('hex', p + 17, p + 20)}`);
    if (cmds.length) cmds.push({ x, y, k: 'color' });
    p += 25;
    for (let i = 0; i < 3; i++) text(); // the thread
    p += 8;
    const last = p + 7 + b.readUInt32BE(p + 3);
    for (p += 10; p < last;) {
      const cut = b[p] === 0x80 && b[p + 1] === 3, jump = b[p] === 0x80 && b[p + 1] === 1;
      if (jump) { x += b.readInt16BE(p + 2) / 10; y += b.readInt16BE(p + 4) / 10; } else if (b[p] !== 0x80) { x += b.readInt8(p) / 10; y += b.readInt8(p + 1) / 10; }
      if (cut || jump || b[p] !== 0x80) cmds.push({ x, y, k: cut ? 'trim' : jump ? 'jump' : 'stitch' });
      p += jump ? 8 : 2;
    }
    p = end;
  }
  return { cmds, colors };
}
const READERS = {
  vp3: decodeVp3, dst: decodeDst, pes: decodePes, jef: decodeJef, exp: decodeExp,
  tap: (bytes) => decodeDst(Buffer.concat([Buffer.alloc(512), bytes])), // a DST without its header
};
const FORMATS = Object.keys(READERS);
/** What a machine file holds, in the words of the status bar. */
function inFile(ext, bytes) {
  const { cmds } = READERS[ext](bytes);
  const s = stats(cmds);
  return { stitches: s.stitches, changes: s.colors, width: s.width, height: s.height };
}

/** The words and the paper size of a PDF; the letters are glyph numbers, which a table for each font translates. */
function pdf(b) {
  const objects = {};
  for (const m of b.toString('latin1').matchAll(/(\d+) 0 obj\n([\s\S]*?)(?:endobj|stream\n)/g)) {
    const at = m.index + m[0].length, length = Number(/\/Length (\d+)/.exec(m[2])?.[1]);
    const data = m[0].endsWith('stream\n') && b.subarray(at, at + length);
    objects[m[1]] = { words: m[2], data: data && /FlateDecode/.test(m[2]) && !/\/Image/.test(m[2]) ? inflateSync(data).toString('latin1') : '' };
  }
  const all = Object.values(objects), letters = {};
  for (const { words: w } of all) for (const [, font, id] of w.matchAll(/\/(F[01]) (\d+) 0 R/g))
    letters[font] = Object.fromEntries([...objects[/\/ToUnicode (\d+)/.exec(objects[id].words)[1]].data.matchAll(/<([0-9A-F]{4})> <([0-9A-F]+)>/gi)].map(([, g, to]) => [g.toUpperCase(), Buffer.from(to, 'hex').swap16().toString('utf16le')]));
  const plain = (t) => t.replace(/\\([0-7]{1,3}|[^])/g, (_, c) => (/[0-7]/.test(c) ? String.fromCharCode(parseInt(c, 8)) : ({ b: '\b', t: '\t', n: '\n', f: '\f', r: '\r' }[c] ?? c)));
  let font, text = '';
  for (const { data } of all) for (const m of data.matchAll(/\/(F[01]) [\d.]+ Tf|(?:<([0-9A-F]+)>|\(([^]*?)\)) Tj\nET/gi)) {
    if (m[1]) font = letters[m[1]];
    else text += `${(m[2] ?? Buffer.from(plain(m[3]), 'latin1').toString('hex')).toUpperCase().match(/.{4}/g).map((g) => font[g] ?? '?').join('')}\n`;
  }
  return { text, pages: /\/MediaBox \[0 0 ([\d. ]+)\]/.exec(b.toString('latin1'))[1] };
}
/** A PNG with 8 bits a colour: its size, the part that is see-through, and how far to the right a colour lies (0 to 1). */
function picture(b) {
  const [width, height] = [b.readUInt32BE(16), b.readUInt32BE(20)], n = { 2: 3, 6: 4 }[b[25]], parts = [];
  for (let p = 8; p < b.length; p += 12 + b.readUInt32BE(p)) if (b.toString('latin1', p + 4, p + 8) === 'IDAT') parts.push(b.subarray(p + 8, p + 8 + b.readUInt32BE(p)));
  const raw = inflateSync(Buffer.concat(parts)), row = width * n, seen = { black: [0, 0], red: [0, 0] };
  let above = Buffer.alloc(row), clear = 0;
  for (let y = 0; y < height; y++) {
    const kind = raw[y * (row + 1)], line = Buffer.from(raw.subarray(y * (row + 1) + 1, (y + 1) * (row + 1)));
    for (let i = 0; i < row; i++) {
      const left = i < n ? 0 : line[i - n], up = above[i], corner = i < n ? 0 : above[i - n], guess = left + up - corner;
      const [dl, du, dc] = [left, up, corner].map((v) => Math.abs(guess - v));
      line[i] += [0, left, up, (left + up) >> 1, dl <= du && dl <= dc ? left : du <= dc ? up : corner][kind];
    }
    for (let x = 0; x < width; x++) {
      const [r, g, blue, a = 255] = line.subarray(x * n, x * n + n);
      if (a < 20) { clear++; continue; }
      const color = a < 250 ? null : Math.max(r, g, blue) < 70 ? 'black' : r > 110 && g < 80 && blue < 100 ? 'red' : null;
      if (color) { seen[color][0]++; seen[color][1] += x / width; }
    }
    above = line;
  }
  return { width, height, clear: clear / (width * height), at: (color) => seen[color][1] / seen[color][0] };
}
/** Outlines as SVG: size in mm, colour of every group, points, separate lines, and how far to the right the first shape lies. */
function svg(b) {
  const s = b.toString('utf8'), paths = [...s.matchAll(/ d="([^"]+)"/g)].map((m) => m[1]);
  const xs = [...paths[0].matchAll(/(-?[\d.]+) -?[\d.]+/g)].map((m) => Number(m[1])), left = Number(/viewBox="(-?[\d.]+)/.exec(s)[1]);
  const [width, height] = ['width', 'height'].map((k) => Number(new RegExp(` ${k}="([\\d.]+)mm"`).exec(s)[1]));
  const count = (re) => paths.reduce((n, d) => n + d.match(re).length, 0);
  return { width, height, first: xs.reduce((a, x) => a + x, 0) / xs.length - left, colors: [...s.matchAll(/<g [\s\S]*?(#[0-9a-f]{6})/g)].map((m) => m[1]), points: count(/-?[\d.]+ -?[\d.]+/g), lines: count(/M/g) };
}
/** The same from a DXF, of the points themselves. */
function dxf(b) {
  const lines = b.toString('latin1').split(/\r?\n/).map((l) => l.trim()), xs = [], ys = [], first = [];
  let layer;
  for (let i = lines.indexOf('ENTITIES') + 1, on = false; i + 1 < lines.length; i += 2) {
    const [code, value] = [lines[i], lines[i + 1]];
    if (code === '0') on = value === 'VERTEX';
    else if (on && code === '8') layer ??= value;
    if (on && code === '10') { xs.push(Number(value)); if (lines[i - 1] === layer) first.push(Number(value)); }
    if (on && code === '20') ys.push(Number(value));
  }
  return { width: Math.max(...xs) - Math.min(...xs), height: Math.max(...ys) - Math.min(...ys), first: first.reduce((a, x) => a + x, 0) / first.length };
}
/** The files in a ZIP that packs without squeezing. */
function unzip(b) {
  const files = {};
  for (let p = 0; b.readUInt32LE(p) === 0x04034b50;) {
    const name = p + 30 + b.readUInt16LE(p + 26), end = name + b.readUInt32LE(p + 18);
    files[b.toString('utf8', p + 30, name)] = b.subarray(name, end);
    p = end;
  }
  return files;
}

// ---------------------------------------------------------------- files the tests bring along

const folder = mkdtempSync(join(tmpdir(), 'kasnak-files-'));
process.on('exit', () => rmSync(folder, { recursive: true, force: true }));
const put = (name, bytes) => { writeFileSync(join(folder, name), bytes); return join(folder, name); };
const own = (name) => fileURLToPath(new URL(`../../${name}`, import.meta.url));
const sample = (ext) => own(`samples/machine/kasnak-sample.${ext}`);

/** SEW and U01 are only read, never written by Kasnak: the sample design, packed as docs/formats describes them. */
function sew(jef) {
  const head = Buffer.alloc(0x1d78), colors = jef.readUInt32LE(0x18);
  head.writeUInt16LE(colors);
  for (let i = 0; i < colors; i++) head.writeUInt16LE(jef.readUInt32LE(0x74 + 4 * i), 2 + 2 * i);
  return Buffer.concat([head, jef.subarray(jef.readUInt32LE(0))]);
}
function u01(jef) {
  const code = { stitch: 0, jump: 1, trim: 7, end: 18 };
  let [x, y, needle] = [0, 0, 1];
  const records = [[0x80 | (8 + needle), 0, 0]];
  for (const c of decodeJef(jef).cmds) {
    const [dx, dy] = [Math.round((c.x - x) * 10), Math.round((y - c.y) * 10)]; // Y up
    records.push([0x80 | (dy < 0 ? 0x40 : 0) | (dx < 0 ? 0x20 : 0) | (c.k === 'color' ? 8 + ++needle : code[c.k]), Math.abs(dy), Math.abs(dx)]);
    [x, y] = [c.x, c.y];
  }
  return Buffer.concat([Buffer.alloc(128, '0'), Buffer.alloc(128), Buffer.from(records.flat())]);
}
const SAMPLES = Object.fromEntries([...FORMATS.map((ext) => [ext, sample(ext)]), ['sew', put('kasnak-sample.sew', sew(readFileSync(sample('jef'))))], ['u01', put('kasnak-sample.u01', u01(readFileSync(sample('jef'))))]]);

/** Drawings of our own: size in mm (the third number is the width to ask for) and colours. */
const DRAWINGS = {
  'units_mm.svg': { size: [44.7, 27], colors: ['#0047ab', '#c8102e', '#ffcd00'] },
  'units_in.svg': { size: [101.6, 50.8], colors: ['#8a8d8f'] },
  'logo_holes.svg': { size: [80, 34.5, 80], colors: ['#0047ab', '#00843d', '#c8102e', '#ffcd00'] },
  // one drawing in three formats; its colour gradient becomes the colour in the middle
  ...Object.fromEntries(['svg', 'pdf', 'ai'].map((ext) => [`vector_logo.${ext}`, { size: [85, 75.5], colors: ['#059669', '#111111', '#1d4ed8', '#444444', '#7c2d12', '#7c3aed', '#800080', '#c8102e', '#facc15'] }])),
};

const LETTER = Buffer.from('Dear customer, this is a letter and not a design. '.repeat(40));
const machine = Object.fromEntries(FORMATS.map((ext) => [ext, readFileSync(sample(ext))]));
const kas = readFileSync(own('../apps/site/design/word.kas'));
const half = (b) => b.subarray(0, b.length >> 1);
const NONE = Buffer.alloc(0), NO = /Couldn’t open the file: ../;
/** Broken and foreign files, with what the app must say; a number = it opens what is left, with so many warnings. */
const BAD = {
  'half.kas': [half(kas), NO], 'empty.kas': [NONE, NO], 'letter.kas': [LETTER, NO], 'machine-file.kas': [machine.vp3, NO],
  'half.vp3': [half(machine.vp3), NO], 'half.dst': [half(machine.dst), 2], 'half.pes': [half(machine.pes), 1], 'half.jef': [half(machine.jef), 1], 'half.tap': [half(machine.tap), 1],
  ...Object.fromEntries(Object.keys(SAMPLES).map((ext) => [`empty.${ext}`, [NONE, NO]])),
  ...Object.fromEntries(['vp3', 'pes', 'jef', 'sew', 'u01'].map((ext) => [`letter.${ext}`, [LETTER, NO]])),
  // not letter.txt: an iPhone shows it and letter.kas under one name
  'note.txt': [LETTER, /note\.txt isn’t a supported file type/], 'no ending': [LETTER, /no ending isn’t a supported file type/],
  'rose.hus': [LETTER, /HUS/], 'rose.emb': [LETTER, /rose\.emb: preview only.*export the design as VP3, DST or PES/],
};
const pick = (table, ...names) => Object.fromEntries(names.map((name) => [name, table[name]]));
const NOT_A_DESIGN = { 'letter.dst': LETTER, 'letter.exp': LETTER, 'letter.tap': LETTER, 'design.dst': kas };
const WRONG_ENDING = { 'really-dst.pes': machine.dst, 'really-pes.dst': machine.pes, 'really-vp3.jef': machine.vp3, 'really-jef.vp3': machine.jef };
const LARGE = put('large.svg', `<svg xmlns="http://www.w3.org/2000/svg" width="160mm" height="120mm" viewBox="0 0 160 120">${Array.from({ length: 48 }, (_, i) => `<rect x="${(i % 8) * 20}" y="${Math.floor(i / 8) * 20}" width="18" height="18" fill="${['#c8102e', '#0047ab', '#ffcd00', '#009b48'][i >> 3 & 3]}"/>`).join('')}</svg>`);
const MY_THREADS = put('my-threads.csv', 'brand,code,name,hex\nAda,101,Leaf,#0a7d33\nAda,102,"Rose, light",#f4a6b8\nAda,103,Gül kurusu,#b76e79\n');
const NAMES_LIST = put('team.csv', 'Number;Name\r\n7;Zoë\r\n8;"O’Neil; ""Max"""\r\n9;İpek\r\n');

// ---------------------------------------------------------------- the app's own words

const words = (app, sel) => app.ev(`(document.querySelector(${JSON.stringify(sel)})?.textContent ?? '').replace(/\\s+/g, ' ').trim()`);
const title = (app) => words(app, '.k-modal-title');
/** The status bar: what the app says about the design (a phone hides some of it). */
async function told(app) {
  const [size, sewn, colors] = await Promise.all(['.s-size', '.s-stitches', '.s-colors'].map((s) => words(app, `.k-statusbar ${s}`)));
  const n = (re, s) => Number((re.exec(s)?.[1] ?? '').replaceAll(',', ''));
  return { stitches: n(/([\d,]+)/, sewn), changes: n(/· ([\d,]+)/, colors), width: n(/([\d.,]+) ×/, size), height: n(/× ([\d.,]+)/, size) };
}
/** Machine files count in tenths of a millimetre. */
function same(found, expected, what) {
  const { width, height, ...counts } = expected;
  equal({ stitches: found.stitches, changes: found.changes }, counts, what);
  ok(Math.abs(found.width - width) < 0.16 && Math.abs(found.height - height) < 0.16, `${what}: ${found.width} × ${found.height} mm instead of ${width} × ${height}`);
}
const objects = async (app) => (await design(app)).objects;
/** The thread of every object, in sewing order. */
const threads = async (app) => { const d = await design(app); return d.objects.map((o) => d.palette[o.thread]); };
/** Machines know a fixed set of colours; the file gets the nearest one. */
const near = (found, expected) => {
  const rgb = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
  ok(found.length === expected.length && found.every((c, i) => rgb(c).every((v, k) => Math.abs(v - rgb(expected[i])[k]) <= 64)), `colours ${found} instead of ${expected}`);
};
/** The open designs: name, "here" for the one on the screen, "changed". */
const tabs = (app) => app.ev(`[...document.querySelectorAll('.k-tab')].map((t) => [t.querySelector('.k-tab-title').textContent, t.matches('.active') && 'here', t.querySelector('.k-tab-dirty') && 'changed'].filter(Boolean).join(', '))`);
const toasts = (app) => app.ev(`[...document.querySelectorAll('.k-toast')].map((t) => t.innerText.replace(/\\s+/g, ' ').trim())`);

/** Takes away what the app has said so far. */
const forget = async (app) => { while ((await toasts(app)).length) await app.press(/^Dismiss$/, '.k-toast button').catch(() => {}); };

/** Runs a table one after the other, with `left` designs open before each entry, and tells all failures together. */
async function each(app, table, run, left) {
  const wrong = [];
  for (const [name, entry] of Object.entries(table)) {
    try { await run(name, entry); } catch (e) {
      wrong.push(`${name}: ${e.message}`);
      await app.shot(`${app.shots}-${name}.png`).catch(() => {});
      for (let i = 0; i < 3 && (await title(app)); i++) await app.press(/^(Close|Cancel)$/, '.k-modal button').catch(() => app.key('Escape'));
    }
    await close(app, left);
  }
  if (wrong.length) throw new Error(`${wrong.length} of ${Object.keys(table).length}:\n  - ${wrong.join('\n  - ')}`);
}

// ---------------------------------------------------------------- steps

/** A headless browser has no window to pick a file: it holds the question until `give` answers it. */
const start = async (app) => {
  app.seen = {};
  if (app.kind === 'browser') await app.send('Page.setInterceptFileChooserDialog', { enabled: true });
  await intoEditor(app);
};
/** Gives the app the file it asked for. A device has it already: from `start.files`, or saved by the app itself. */
async function give(app, path) {
  if (app.kind !== 'browser') return app.pickFile(fileNamed(path));
  const { result } = await until('the question for a file', async () => {
    const r = await app.send('Runtime.evaluate', { expression: `document.querySelector('body > input[type=file]')` });
    return r.result.objectId && r;
  });
  await app.send('DOM.setFileInputFiles', { files: [path], objectId: result.objectId });
}
/** An entry of the File menu. */
async function menu(app, entry) {
  await app.press(/^(Main )?menu$/i);
  await app.press(/^File/, '[role=menuitem]');
  await app.press(entry, '[role=menuitem]');
  await sleep(300);
}
/** Open… (or another entry that asks for a file); the first machine file asks how to read them all. */
async function open(app, path, { by = /^Open…/, first = false } = {}) {
  await menu(app, by);
  await give(app, path);
  if (!first) return;
  await until('the question how to read machine files', async () => (await title(app)) === 'Opening machine files');
  await app.press(/^Open$/, '.k-modal-footer button');
}
/** Closes what was opened, until `left` designs are there; the last one leaves an empty hoop. */
async function close(app, left = 0) {
  for (let n = (await tabs(app)).length; n > left; n--) {
    await menu(app, /^Close tab/);
    await until('the tab to close', async () => (n > 1 ? (await tabs(app)).length < n : !(await objects(app)).length));
  }
}
/** The properties: a phone folds them, sideways behind a button with an arrow. */
async function panel(app) {
  if (!(await app.box('.k-properties'))?.h) await app.press(/^(Properties$|Show the properties panel)/);
  await until('the properties', async () => (await app.box('.k-properties'))?.h > 40);
  await sleep(300);
}
/** Types into a field in place of what is there. */
async function fill(app, re, sel, text) {
  await app.press(re, sel);
  await until(`the field ${sel}`, () => app.typing());
  await app.settle();
  await app.write(text);
}
/** The file the app just wrote: another one than the last of that name. */
async function saved(app, ending) {
  await app.confirmSave();
  const file = await until(`the saved ${ending} file`, async () => { const f = await app.savedFile(ending.toLowerCase()); return f && !app.seen[f.name]?.equals(f.bytes) && f; });
  app.seen[file.name] = file.bytes;
  return { ...file, path: put(file.name, file.bytes) };
}
/** Opens the export window with its button and picks formats; leaves it open. */
async function exportWindow(app, formats) {
  await app.press(/^Export$/, '.k-topbar button');
  await until('the export window', async () => (await title(app)) === 'Export machine file');
  for (const f of FORMATS) {
    const on = await app.ev(`[...document.querySelectorAll('.k-format')].find((e) => e.querySelector('.k-format-ext').textContent === '.${f}').querySelector('input').checked`);
    if (on !== formats.includes(f)) await app.press(new RegExp(`^\\.${f}`), '.k-format');
  }
}
/** A black rectangle, a red circle and red letters: what most checks start from. */
async function threeThings(app) {
  await draw(app, 'tool.rect', [0.22, 0.3, 0.45, 0.42]);
  await draw(app, 'tool.ellipse', [0.55, 0.3, 0.78, 0.42]);
  await app.press(/./, '.k-thread-swatch');
  await app.press(/^3\./, '.k-palette-popover button');
  await until('the red thread', async () => (await objects(app))[1].thread === 2);
  ok(await command(app, 'edit.deselect'), 'nothing selected');
  ok(await command(app, 'edit.addText'), 'a text');
  await until('the text box', () => app.typing());
  await app.settle();
  await app.type('Ada');
  await app.press(/^Done$/);
  await until('the text', async () => (await objects(app))[2]?.shape.text === 'Ada');
  await settled(app);
}
/** The stitches of a change come a moment after it. */
async function settled(app) {
  let last = '';
  return until('the stitches', async () => { const now = await told(app); const still = now.stitches > 0 && JSON.stringify(now) === last; last = JSON.stringify(now); await sleep(400); return still && now; });
}

/** What a large design has to go through. */
async function heavy(app, path) {
  await open(app, path);
  await until('the design', async () => (await objects(app)).length > 20, 60000);
  const [mine, said] = [await objects(app), await settled(app)];
  ok(await command(app, 'edit.selectAll'), 'all of it');
  await app.press(/./, '.k-thread-swatch');
  await app.press(/^5\./, '.k-palette-popover button');
  await until('one thread for all', async () => (await objects(app)).every((o) => o.thread === 4), 60000);
  await until('no colour change', async () => (await told(app)).changes !== said.changes, 60000);
  await app.press(/^Undo/);
  await until('the colours to come back', async () => (await told(app)).changes === said.changes, 60000);
  equal(await objects(app), mine, 'the objects after Undo');
  await menu(app, /^Save(?! As| as)/);
  ok((await saved(app, '.kas')).bytes.length > 5000, 'saved');
  await until('the design to count as saved', async () => !(await tabs(app))[0].includes('changed'), 60000);
  await exportWindow(app, ['dst']);
  await app.press(/^Export as DST$/, '.k-modal-footer button');
  same(inFile('dst', (await saved(app, '.dst')).bytes), said, 'in the machine file');
}
/** Cuts the network, or gives it back. */
async function network(app, on) {
  if (app.kind !== 'browser') return app.offline(!on);
  await app.send('Network.enable');
  await app.send('Network.emulateNetworkConditions', { offline: !on, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
}

export default [
  {
    name: 'Files: a design in all six machine formats, read back and opened again',
    async run(app) {
      await start(app);
      await threeThings(app);
      const said = await told(app);
      ok(said.stitches > 1000 && said.changes === 1 && said.width > 30, `a design to export (${JSON.stringify(said)})`);
      await exportWindow(app, FORMATS);
      ok((await words(app, '.k-modal-body')).includes(`${said.stitches.toLocaleString('en-GB')} stitches · 2 threads · 1 colour change`), 'the window tells what goes into the files');
      await app.press(/^Export 6 formats$/, '.k-modal-footer button');
      const files = {};
      for (const ext of FORMATS) files[ext] = await saved(app, `.${ext}`);
      await until('the window to close', async () => !(await title(app)));
      equal(decodeVp3(files.vp3.bytes).colors, ['#1b1b1b', '#c8102e'], 'colours in the VP3 file');
      await each(app, files, async (ext, file) => {
        equal(file.name, `Untitled design.${ext}`, 'the name of the file');
        same(inFile(ext, file.bytes), said, 'in the file');
        await open(app, file.path, { first: ext === 'vp3' });
        await until('a tab of its own', async () => (await tabs(app)).length === 2);
        same(await settled(app), said, 'opened again');
        const colors = (await threads(app)).map((t) => t.color);
        if (['vp3', 'pes', 'jef'].includes(ext)) near(colors, ['#1b1b1b', '#c8102e']);
        else equal(new Set(colors).size, 2, 'different colours (the file names none)');
      }, 1);
    },
  },
  {
    name: 'Files: all eight machine formats open with their stitches, colours and size',
    start: { files: Object.values(SAMPLES) },
    upright: true,
    async run(app) {
      await start(app);
      await each(app, SAMPLES, async (ext, path) => {
        await open(app, path, { first: ext === 'vp3' });
        await until('its stitches', async () => (await told(app)).stitches > 0);
        same(await settled(app), { stitches: 370, changes: 3, width: 30.5, height: 43.5 }, 'the design');
        const list = await threads(app), colors = list.map((t) => t.color);
        if (['vp3', 'pes', 'jef', 'sew'].includes(ext)) near(colors, ['#00843d', '#c8102e', '#c8102e', '#ffcd00']);
        else equal(new Set(colors).size, 4, 'different colours (the file names none)');
        if (ext === 'u01') equal(list.map((t) => t.name), ['Needle 1', 'Needle 2', 'Needle 3', 'Needle 4'], 'threads');
        ok(!(await tabs(app))[0].includes('changed'), 'a design that was only opened is not a changed one');
      });
    },
  },
  {
    name: 'Files: how machine files are read can be changed, and changed back',
    start: { files: [SAMPLES.vp3] },
    upright: true,
    async run(app) {
      await start(app);
      ok(await command(app, 'file.importOptions'), 'the options open');
      await fill(app, /^Drop stitches shorter than$/, '.k-modal input:not([type=range])', '2');
      await app.key('Enter');
      await app.press(/^Merge colour blocks/, '.k-modal .k-switch');
      await app.choose('#k-lib-imp-chart', /Brother/);
      await app.press(/^Save$/, '.k-modal-footer button');
      await open(app, SAMPLES.vp3);
      const [changed, list] = [await settled(app), await threads(app)];
      ok(changed.stitches > 50 && changed.stitches < 350, `short stitches are left out (${changed.stitches} of 370)`);
      equal(changed.changes, 2, 'colour changes, with the two red blocks in one');
      ok(list.every((t) => /Brother/.test(t.brand)), `threads of the chosen chart (${list.map((t) => t.brand)})`);
      ok((await toasts(app)).some((t) => t.includes(`${370 - changed.stitches} tiny stitches`)), `the app tells what it left out (${await toasts(app)})`);
      ok(await command(app, 'file.importOptions'), 'the options open');
      await app.press(/^Keep files as they are$/, '.k-modal-footer button');
      await app.press(/^Save$/, '.k-modal-footer button');
      await open(app, SAMPLES.vp3);
      await until('a second tab', async () => (await tabs(app)).length === 2);
      same(await settled(app), { stitches: 370, changes: 3, width: 30.5, height: 43.5 }, 'read as it is');
    },
  },
  {
    name: 'Files: a machine file and a drawing are added to the open design',
    start: { files: [SAMPLES.jef, own('samples/svg/units_mm.svg')] },
    async run(app) {
      await start(app);
      const mine = await draw(app, 'tool.rect', [0.3, 0.3, 0.5, 0.45]);
      const alone = await settled(app);
      await open(app, SAMPLES.jef, { by: /^Import SVG or machine file…/, first: true });
      await until('the four parts of the file', async () => (await objects(app)).length === 5);
      const both = await settled(app);
      equal([(await objects(app))[0], (await tabs(app)).length], [mine, 1], 'my own shape, in the same tab');
      ok(both.stitches >= alone.stitches + 340 && both.stitches <= alone.stitches + 370, `the stitches of both (${both.stitches} = ${alone.stitches} + 370)`);
      await open(app, own('samples/svg/units_mm.svg'), { by: /^Import SVG or machine file…/ });
      await app.press(/^Import$/, '.k-modal-footer button');
      await until('the three shapes of the drawing', async () => (await objects(app)).length === 8);
      await app.press(/^Undo/);
      await until('the drawing to go', async () => (await objects(app)).length === 5);
      await app.press(/^Undo/);
      await until('the machine file to go', async () => (await objects(app)).length === 1);
      equal(await objects(app), [mine], 'my own shape');
    },
  },
  {
    name: 'Files: drawings from other programs come in at their own size or the size asked for',
    start: { files: Object.keys(DRAWINGS).map((name) => own(`samples/svg/${name}`)) },
    upright: true,
    async run(app) {
      await start(app);
      await each(app, DRAWINGS, async (name, { size, colors }) => {
        await open(app, own(`samples/svg/${name}`));
        await until('the question about the size', async () => /^Import (SVG|vector artwork)$/.test(await title(app)));
        if (size[2]) { await fill(app, /^Width$/, '.k-modal input:not([type=range])', String(size[2])); await app.key('Enter'); } else await app.press(/^Keep the original size/, '.k-modal .k-switch');
        await app.press(/^Import$/, '.k-modal-footer button');
        await until('the window to close', async () => !(await title(app)));
        const now = await settled(app);
        // stitches reach a little over the outline
        ok(now.width > size[0] - 0.5 && now.width < size[0] + 1.6 && now.height > size[1] - 0.5 && now.height < size[1] + 1.6, `${now.width} × ${now.height} mm instead of ${size[0]} × ${size[1]}`);
        equal([...new Set((await threads(app)).map((t) => t.color))].sort(), colors, 'the colours');
        equal((await tabs(app))[0].split(', ')[0], name.replace(/\..*/, ''), 'the name of the design');
      });
    },
  },
  {
    name: 'Files: saved, changed, saved again, closed and opened: nothing is lost',
    async run(app) {
      await start(app);
      await threeThings(app);
      ok(await command(app, 'edit.deselect'), 'nothing selected');
      await panel(app);
      await fill(app, /^/, '#k-design-name', 'Gül bahçesi');
      await app.key('Enter');
      await app.press(/^Info and notes/);
      await fill(app, /^/, '#k-design-author', 'Ada');
      await app.choose('select[aria-label="Hoop"]', /240 × 150/);
      await fill(app, /^Thread name, Red$/, 'input', 'Rose');
      // the last words are saved at once, without closing the field; a phone held sideways hides the menu while typing
      await fill(app, /^/, '#k-design-notes', 'Two of each.\nWash cold.');
      if (!(await app.has(/^(Main )?menu$/i))) await app.tap(...(await emptySpot(app, '.k-properties')));
      await menu(app, /^Save(?! As| as)/);
      const first = await saved(app, '.kas');
      equal(first.name, 'Gül bahçesi.kas', 'the name of the file');
      await until('the design to count as saved', async () => (await tabs(app))[0] === 'Gül bahçesi, here');

      await draw(app, 'tool.rect', [0.4, 0.7, 0.6, 0.8]);
      await panel(app);
      await fill(app, /^Name$/, 'input', 'Stem');
      await app.key('Enter');
      await fill(app, /^Angle$/, 'input:not([type=range])', '30');
      await app.key('Enter');
      await app.press(/^Lock$/, '.k-properties button');
      await until('the changes', async () => { const o = (await objects(app))[3]; return o.name === 'Stem' && o.locked && JSON.stringify(o.stitch).includes('30'); });
      const [mine, said] = [await design(app), await settled(app)];
      equal([mine.meta.name, mine.meta.author, mine.meta.notes, mine.settings.hoop, mine.palette[2].name], ['Gül bahçesi', 'Ada', 'Two of each.\nWash cold.', '240x150', 'Rose'], 'what was typed and chosen');
      ok((await tabs(app))[0].includes('changed'), 'it is marked as changed');
      await menu(app, /^Save(?! As| as)/); // to the same file: no question where
      const second = await until('the file with the changes', async () => { const file = await app.savedFile('.kas'); return !file.bytes.equals(first.bytes) && file; });
      equal(second.name, first.name, 'the same file');
      await until('the design to count as saved', async () => (await tabs(app))[0] === 'Gül bahçesi, here');

      await close(app); // without a question
      await open(app, put(second.name, second.bytes));
      await until('the design', async () => (await objects(app)).length === 4);
      equal(await design(app), mine, 'the design');
      same(await settled(app), said, 'its stitches');
      equal(await tabs(app), ['Gül bahçesi, here'], 'the open designs');
    },
  },
  {
    name: 'Files: closing a changed design asks, and every answer does what it says',
    async run(app) {
      await start(app);
      const shape = await draw(app);
      const ask = async () => { await menu(app, /^Close tab/); await until('the question', async () => (await title(app)) === 'Save changes?'); ok(/“Untitled design”/.test(await words(app, '.k-modal')), 'it names the design'); };
      await ask();
      await app.press(/^Cancel$/, '.k-modal-footer button');
      equal([await objects(app), await tabs(app)], [[shape], ['Untitled design, here, changed']], 'after Cancel');
      await ask();
      await app.press(/^Save$/, '.k-modal-footer button');
      const file = await saved(app, '.kas');
      await until('it to close after Save', async () => !(await objects(app)).length);
      await draw(app, 'tool.ellipse');
      await sleep(3000); // unsaved work is kept for a crash; that copy has to go too
      await ask();
      await app.press(/^Don’t save$/, '.k-modal-footer button');
      await until('it to close after Don’t save', async () => !(await objects(app)).length);
      await sleep(500);
      await app.again();
      equal([(await objects(app)).length, await title(app)], [0, ''], 'objects and questions after a restart');
      if (app.kind === 'browser') await app.send('Page.setInterceptFileChooserDialog', { enabled: true });
      await open(app, file.path);
      await until('the saved one', async () => (await objects(app)).length === 1);
      equal(await objects(app), [shape], 'what Save kept');
    },
  },
  // a phone's file list shows only a few at a time
  ...[['broken and foreign files', ['browser'], BAD], ['a few broken files', ['android', 'ios'], pick(BAD, 'half.kas', 'letter.kas', 'half.dst', 'empty.vp3', 'note.txt')]].map(([which, on, files]) => ({
    name: `Files: ${which} are refused in plain words, or opened with a warning`,
    on,
    start: { files: Object.keys(files).map((name) => put(name, files[name][0])) },
    upright: true,
    async run(app) {
      await start(app);
      ok(await command(app, 'file.importOptions'), 'the options open'); // so that no file asks for them
      await app.press(/^Save$/, '.k-modal-footer button');
      const mine = await draw(app);
      await each(app, files, async (name, [, expected]) => {
        await forget(app);
        await open(app, join(folder, name));
        const said = await until('a word about the file', async () => (await toasts(app)).join(' ') || (await words(app, '.k-modal')));
        if (typeof expected === 'number') {
          await until('the part that can be read', async () => (await tabs(app)).length === 2);
          equal(/: (\d+) warnings?/.exec(said)?.[1], String(expected), `warnings in "${said}"`);
          await app.press(/^Details$/, '.k-toast button');
          await until('what is wrong with the file', async () => /damaged|incomplete|end|cut|truncated|missing/i.test(await words(app, '.k-modal-body')));
          await app.press(/^Close$/, '.k-modal-footer button');
          const { stitches } = await settled(app);
          ok(stitches > 100 && stitches < 370, `${stitches} stitches from half a file of 370`);
          return;
        }
        ok(expected.test(said), `it says "${said}" instead of ${expected}`);
        if (await title(app)) await app.press(/^(Close|Cancel)$/, '.k-modal-footer button');
        equal([await objects(app), await tabs(app)], [[mine], ['Untitled design, here, changed']], 'the open design');
      }, 1);
      await forget(app);
      await draw(app, 'tool.ellipse', [0.62, 0.3, 0.9, 0.5]);
      await menu(app, /^Save(?! As| as)/);
      const file = await saved(app, '.kas');
      ok(file.bytes.subarray(0, 2).toString() === 'PK', 'the design is still saved');
    },
  })),
  {
    name: 'Files: something else that is only called a design is refused',
    start: { files: Object.keys(NOT_A_DESIGN).map((name) => put(name, NOT_A_DESIGN[name])) },
    upright: true,
    async run(app) {
      await start(app);
      ok(await command(app, 'file.importOptions'), 'the options open');
      await app.press(/^Save$/, '.k-modal-footer button');
      const mine = await draw(app);
      await each(app, NOT_A_DESIGN, async (name) => {
        await forget(app);
        await open(app, join(folder, name));
        await until('a word about the file', async () => (await toasts(app)).length || ((await tabs(app)).length > 1 && !(await app.box('.k-busy'))));
        await sleep(500);
        equal(await tabs(app), ['Untitled design, here, changed'], `the open designs (it says ${JSON.stringify(await toasts(app))} and ${JSON.stringify(await told(app))})`);
        equal(await objects(app), [mine], 'the open design');
      }, 1);
    },
  },
  {
    name: 'Files: a machine file with the wrong ending still opens',
    start: { files: Object.keys(WRONG_ENDING).map((name) => put(name, WRONG_ENDING[name])) },
    upright: true,
    async run(app) {
      await start(app);
      ok(await command(app, 'file.importOptions'), 'the options open');
      await app.press(/^Save$/, '.k-modal-footer button');
      await each(app, WRONG_ENDING, async (name) => {
        await open(app, join(folder, name));
        await until('its stitches', async () => (await told(app)).stitches > 0);
        same(await settled(app), { stitches: 370, changes: 3, width: 30.5, height: 43.5 }, 'the design');
      });
    },
  },
  {
    name: 'Files: pictures and outlines show the design as it is',
    async run(app) {
      await start(app);
      await threeThings(app);
      const said = await told(app), tall = said.height / said.width;
      const sides = (p) => ({ black: p.at('black') < 0.5, red: p.at('red') > 0.5, clear: p.clear > 0.3, solid: p.clear === 0 });
      const vector = (what, format, mirror) => async () => {
        await menu(app, /^Export outlines/);
        await app.press(what, '.k-modal [role=radio]');
        await app.press(new RegExp(`^${format}`), '.k-modal .k-segmented button');
        if (mirror) await app.press(/^Mirror/, '.k-modal .k-switch');
        await app.press(new RegExp(`^Save ${format}…$`), '.k-modal-footer button');
      };
      const size = (o) => ok(Math.abs(o.width - said.width) < 1.6 && Math.abs(o.height - said.height) < 1.6, `${o.width} × ${o.height} mm instead of ${said.width} × ${said.height}`);
      await each(app, {
        'a picture': {
          file: 'Untitled design.png',
          make: async () => { await menu(app, /^Export PNG picture…/); await app.press(/^Export PNG$/, '.k-modal-footer button'); },
          check: (b) => { const p = picture(b); equal([p.width, Math.abs(p.height - 1600 * tall) < 2], [1600, true], 'size'); equal(sides(p), { black: true, red: true, clear: true, solid: false }, 'what it shows'); },
        },
        'a small picture on white': {
          file: '.png', // the second of this name: Android and iOS put a number behind it
          make: async () => {
            await menu(app, /^Export PNG picture…/);
            await fill(app, /^Width$/, '.k-modal input:not([type=range])', '400');
            await app.key('Enter');
            await app.press(/^Transparent background$/, '.k-modal .k-switch');
            await app.press(/^Export PNG$/, '.k-modal-footer button');
          },
          check: (b) => { const p = picture(b); equal(p.width, 400, 'width'); equal(sides(p), { black: true, red: true, clear: false, solid: true }, 'what it shows'); },
        },
        'outlines, SVG': {
          file: 'Untitled design-outlines.svg',
          make: vector(/^Outlines/, 'SVG'),
          check: (b) => { const o = svg(b); size(o); equal(o.colors, ['#1b1b1b', '#c8102e', '#c8102e'], 'colours'); ok(o.first < o.width / 2, 'the black shape is on the left'); },
        },
        'stitch lines, SVG': {
          file: 'Untitled design-stitches.svg',
          make: vector(/^Stitch lines/, 'SVG'),
          check: (b) => { const o = svg(b); size(o); equal(o.colors, ['#1b1b1b', '#c8102e'], 'colour blocks'); equal(o.points - o.lines, said.stitches, 'stitches'); },
        },
        'outlines for a cutter, DXF': {
          file: 'Untitled design-outlines.dxf',
          make: vector(/^Outlines/, 'DXF'),
          check: (b) => { const o = dxf(b); size(o); ok(o.first < o.width / 2, 'the black shape is on the left'); },
        },
        'mirrored outlines, DXF': {
          file: 'Untitled design-outlines-mirrored.dxf',
          make: vector(/^Outlines/, 'DXF', true),
          check: (b) => { const o = dxf(b); size(o); ok(o.first > o.width / 2, 'the black shape is on the right'); },
        },
      }, async (name, { file, make, check }) => { await make(); check((await saved(app, file)).bytes); await until('the window to close', async () => !(await title(app))); }, 1);
      // and back: the outlines are a design again
      const outlines = await app.savedFile('-outlines.svg');
      await open(app, put(outlines.name, outlines.bytes));
      await app.press(/^Keep the original size/, '.k-modal .k-switch');
      await app.press(/^Import$/, '.k-modal-footer button');
      await until('the outlines as shapes', async () => (await tabs(app)).length === 2 && (await objects(app)).length >= 3);
      size(await settled(app));
    },
  },
  {
    name: 'Files: papers and lists tell what the design holds',
    async run(app) {
      await start(app);
      await threeThings(app);
      const said = await told(app), n = said.stitches.toLocaleString('en-GB');
      const paper = (kind, size) => async () => {
        await menu(app, /^Print/);
        await app.press(kind, '.k-prod-kind');
        await app.press(size, '.k-modal .k-segmented button');
        if (await app.ev(`!!document.querySelector('#k-report-customer')`)) await fill(app, /^/, '#k-report-customer', 'Gül İnşaat');
        await app.press(/^Save PDF…$/, '.k-modal-footer button');
      };
      const A4 = '595.2756 841.8898', LETTER_SIZE = '612 792';
      const tells = (size, ...lines) => (b) => {
        const { text, pages } = pdf(b);
        equal(pages, size, 'paper');
        equal(lines.filter((l) => !text.includes(l)), [], `missing in "${text.slice(0, 300)}…"`);
      };
      await each(app, {
        'worksheet on A4': { file: 'Untitled design-worksheet.pdf', make: paper(/^Worksheet/, /^A4$/), check: tells(A4, n, 'Black', 'Red', '100 × 100') },
        'approval sheet on Letter': { file: 'Untitled design-approval.pdf', make: paper(/^Approval sheet/, /^Letter$/), check: tells(LETTER_SIZE, 'Gül İnşaat', n, 'Black', 'Red') },
        'placement print': { file: 'Untitled design-placement.pdf', make: paper(/^Placement print/, /^A4$/), check: tells(A4, '100') },
        'thread list': {
          file: 'Untitled design-thread-list.csv',
          make: async () => { ok(await command(app, 'file.shoppingList'), 'the shopping list'); await app.press(/^Save CSV…$/, '.k-modal-footer button'); },
          check: async (b) => {
            const rows = b.toString('utf8').replace(/^\ufeff/, '').trim().split(/\r?\n/), shown = await app.ev(`[...document.querySelectorAll('.k-prod-table tbody td.num:nth-child(2)')].map((e) => e.innerText.trim())`);
            equal([rows.length, /Black/.test(rows[1]), /Red/.test(rows[2])], [4, true, true], `lines in ${JSON.stringify(rows)}`); // titles, two threads, the bobbin
            equal(shown.filter((m, i) => !rows[i + 1].includes(m)), [], `metres in ${JSON.stringify(rows)}`);
            await app.press(/^Close$/, '.k-modal button');
          },
        },
      }, async (name, { file, make, check }) => { await make(); await check((await saved(app, file)).bytes); await until('the window to close', async () => !(await title(app))); }, 1);
    },
  },
  {
    name: 'Files: machine file, worksheet and picture in one go, under a name of my own, twice',
    async run(app) {
      await start(app);
      await draw(app);
      const said = await settled(app);
      await exportWindow(app, ['dst']);
      await fill(app, /./, '#k-export-name', 'Rose/01'); // a stroke cannot be part of a file name
      await app.press(/^Worksheet \(PDF\)$/, '.k-modal .k-switch, .k-modal label');
      await app.press(/^Picture \(PNG\)$/, '.k-modal .k-switch, .k-modal label');
      await app.press(/^Export as DST$/, '.k-modal-footer button');
      const set = async () => [await saved(app, '.dst'), await saved(app, '-worksheet.pdf'), await saved(app, '.png')];
      const [dst, sheet, png] = await set();
      const stem = dst.name.replace('.dst', '');
      ok(/^Rose.?01$/.test(stem) && !stem.includes('/'), `the name (${dst.name})`);
      equal([sheet.name, png.name], [`${stem}-worksheet.pdf`, `${stem}.png`], 'the files next to it');
      same(inFile('dst', dst.bytes), said, 'in the machine file');
      ok(pdf(sheet.bytes).text.includes(said.stitches.toLocaleString('en-GB')), 'the worksheet tells the stitches');
      ok(picture(png.bytes).at('black') > 0, 'the picture shows the shape');
      // the second time without the window
      await draw(app, 'tool.ellipse', [0.62, 0.3, 0.9, 0.5]);
      const more = await settled(app);
      await menu(app, /^Export set/);
      same(inFile('dst', (await set())[0].bytes), more, 'in the second machine file');
      await menu(app, /^Recent exports…/);
      equal((await app.ev(`[...document.querySelectorAll('.k-prod-history-name')].map((e) => e.innerText.split('.').pop())`)).join(' '), 'png pdf dst png pdf dst', 'recent exports, the newest first');
    },
  },
  {
    name: 'Files: a design larger than the hoop, one file for each hooping',
    start: { files: [own('samples/svg/units_in.svg')] },
    async run(app) {
      await start(app);
      await open(app, own('samples/svg/units_in.svg'));
      await app.press(/^Keep the original size/, '.k-modal .k-switch');
      await app.press(/^Import$/, '.k-modal-footer button');
      const whole = await settled(app);
      ok(whole.width > 101, `wider than the hoop of 100 mm (${whole.width})`);
      ok(await command(app, 'arrange.hoopingAuto'), 'a layout of hoopings');
      await until('the hoopings', async () => (await design(app)).hoopings?.length === 2);
      await settled(app);
      await exportWindow(app, ['vp3']);
      const names = /Files: (.+?\.vp3) … (.+?\.vp3)/.exec(await words(app, '.k-hooping-export')).slice(1);
      await app.press(/^Export as VP3$/, '.k-modal-footer button');
      let sum = 0;
      for (const name of names) {
        const s = inFile('vp3', (await saved(app, name)).bytes);
        ok(s.width <= 100 && s.height <= 100 && s.stitches > 100, `${name} fits its hoop: ${JSON.stringify(s)}`);
        sum += s.stitches;
      }
      ok(sum > whole.stitches * 0.9 && sum < whole.stitches * 1.5, `both together hold the design (${sum} stitches, ${whole.stitches} before)`);
    },
  },
  {
    name: 'Files: a list of names goes in, one machine file for each comes out',
    start: { files: [NAMES_LIST] },
    async run(app) {
      await start(app);
      ok(await command(app, 'edit.addText'), 'a text');
      await until('the text box', () => app.typing());
      await app.settle();
      await app.type('Ada');
      await app.press(/^Done$/);
      // over the open properties a panel leaves a small screen at the top: "a function opens over…" in commands-app.mjs
      if (await app.has(/^Properties$/, '.k-sheetbar button') && (await app.box('.k-properties'))?.h > 40) await app.press(/^Properties$/, '.k-sheetbar button');
      ok(await command(app, 'file.roster'), 'the name list');
      await app.press(/^Use the selected text as the name field$/, '.k-fn-panel button');
      await app.press(/^Import CSV…$/, '.k-fn-panel button');
      await give(app, NAMES_LIST);
      const names = ['Zoë', 'O’Neil; "Max"', 'İpek'];
      await until('the names', async () => (await words(app, '.k-lt-roster-count')) === '3 names');
      equal(await app.ev(`[...document.querySelectorAll('.k-lt-roster input[data-cell$=":0"]')].map((e) => e.value).filter(Boolean)`), names, 'the names in the list');
      await app.press(/^Export names$/, '.k-fn-panel button');
      const files = unzip((await saved(app, '.zip')).bytes);
      const sizes = Object.entries(files).map(([name, bytes]) => [name, inFile('vp3', bytes)]);
      equal(sizes.length, 3, `files (${Object.keys(files)})`);
      ok(/Zo.*\.vp3$/.test(sizes[0][0]) && /pek\.vp3$/.test(sizes[2][0]), `files named after the names (${Object.keys(files)})`);
      ok(sizes[1][1].width > sizes[0][1].width * 1.5 && sizes.every(([, s]) => s.stitches > 50), `every file holds its own name (${JSON.stringify(sizes)})`);
      await app.press(/^One file, stop between names/, '.k-fn-panel button');
      await app.press(/^Export names$/, '.k-fn-panel button');
      const all = inFile('vp3', (await saved(app, '.vp3')).bytes);
      equal([all.changes, all.stitches], [2, sizes.reduce((n, [, s]) => n + s.stitches, 0)], 'stops and stitches of all names in one file');
    },
  },
  {
    name: 'Files: a design near the limit of the browser opens, changes, is undone, saved and exported',
    on: ['browser'], // 50 shapes and 30,000 stitches; the apps have no limit and get the next one
    async run(app) {
      await start(app);
      await open(app, LARGE);
      await app.press(/^Keep the original size/, '.k-modal .k-switch');
      await app.press(/^Import$/, '.k-modal-footer button');
      await until('48 shapes', async () => (await objects(app)).length === 48);
      const { stitches } = await settled(app);
      ok(stitches > 24000 && stitches < 30000, `a large design (${stitches} stitches)`);
      await menu(app, /^Save(?! As| as)/);
      const { path } = await saved(app, '.kas');
      await close(app);
      await heavy(app, path);
    },
  },
  {
    name: 'Files: a design of 100,000 stitches opens, changes, is undone, saved and exported',
    on: ['android', 'ios'],
    start: { files: [own('qa/designs/perf_100k.kas')] },
    upright: true,
    async run(app) {
      await start(app);
      await heavy(app, own('qa/designs/perf_100k.kas'));
      ok((await told(app)).stitches > 90000, 'all of its stitches');
    },
  },
  {
    name: 'Files: without a network a design is made, saved, opened and exported',
    on: ['browser', 'android'], // the network of an iPhone simulator is that of its Mac
    async run(app) {
      await start(app);
      await network(app, false);
      try {
        if (app.kind === 'browser') await until('the network to go', () => app.ev('!navigator.onLine')); // the apps never ask whether there is one
        await threeThings(app);
        const [mine, said] = [await design(app), await told(app)];
        await menu(app, /^Save(?! As| as)/);
        const { path } = await saved(app, '.kas');
        await exportWindow(app, ['pes']);
        await app.press(/^Export as PES$/, '.k-modal-footer button');
        same(inFile('pes', (await saved(app, '.pes')).bytes), said, 'in the machine file');
        await close(app);
        await open(app, path);
        await until('the design', async () => (await objects(app)).length === 3);
        equal(await design(app), mine, 'the design');
      } finally { await network(app, true); }
    },
  },
  {
    name: 'Files: another app hands over a design, with Kasnak open and with Kasnak closed',
    on: ['android', 'ios'],
    upright: true,
    async run(app) {
      await start(app);
      const mine = await draw(app);
      await menu(app, /^Save(?! As| as)/);
      await saved(app, '.kas');
      await until('the design to count as saved', async () => !(await tabs(app))[0].includes('changed'));
      await app.openFrom(SAMPLES.vp3);
      await until('the question how to read machine files', async () => (await title(app)) === 'Opening machine files');
      await app.press(/^Open$/, '.k-modal-footer button');
      await until('a tab of its own', async () => (await tabs(app)).length === 2);
      same(await settled(app), { stitches: 370, changes: 3, width: 30.5, height: 43.5 }, 'the design handed over');
      await close(app, 1);
      equal(await objects(app), [mine], 'my own design');
      await app.openFrom(own('../apps/site/design/word.kas'), { stopped: true });
      await until('the design that started the app', async () => (await tabs(app)).some((t) => t.startsWith('word, here')), 30000);
      ok((await settled(app)).stitches > 100, 'with its stitches');
      equal(await title(app), '', 'a window over it');
    },
  },
  {
    name: 'Files: Share… offers the machine files to other apps',
    on: ['android', 'ios'],
    upright: true,
    async run(app) {
      await start(app);
      const mine = await draw(app);
      await exportWindow(app, ['vp3', 'dst']);
      await app.press(/^Share…$/, '.k-modal-footer button');
      if (app.kind === 'android') {
        const files = /Untitled design\.(vp3|dst)|\b2 (files|items)\b/i;
        await until('the share window with two files', () => app.nodes().some((v) => /^android$|resolver/.test(v.pkg) && files.test(v.text)), 25000);
        await app.home();
        await app.front();
      } else {
        await app.system(/2 (Documents|Files|Items)|Untitled design/, { look: true });
        await app.system(/^Close$/);
      }
      await until('the export window to close', async () => !(await title(app)));
      equal([await objects(app), await toasts(app)], [[mine], []], 'the design, and messages');
    },
  },
  {
    name: 'Files: the piece of an appliqué as a file for a cutter, in its true size',
    on: ['android', 'ios'], // the browser engine makes no appliqué
    upright: true,
    async run(app) {
      await start(app);
      const nodes = (await draw(app)).shape.path.subpaths[0].nodes.map((n) => n.p);
      const [width, height] = ['x', 'y'].map((k) => Math.max(...nodes.map((p) => p[k])) - Math.min(...nodes.map((p) => p[k])));
      ok(await command(app, 'tool.applique'), 'the tool');
      await app.press(/^Make the selected shape an appliqué$/, '.k-tool-options button');
      await until('an appliqué', async () => (await objects(app))[0].stitch.type === 'applique');
      await settled(app);
      ok(await command(app, 'file.cutFiles'), 'the cut files');
      await app.press(/^Save DXF…$/, '.k-modal-footer button');
      const cut = dxf((await saved(app, 'Untitled design-cut-pieces.dxf')).bytes);
      // the piece reaches a little under the border
      ok(cut.width > width - 0.1 && cut.width < width + 4 && cut.height > height - 0.1 && cut.height < height + 4, `${cut.width} × ${cut.height} mm for a shape of ${width} × ${height}`);
    },
  },
  {
    name: 'Files: a picture of the design on the product',
    async run(app) {
      await start(app);
      await draw(app, 'tool.ellipse');
      await app.press(/./, '.k-thread-swatch');
      await app.press(/^3\./, '.k-palette-popover button');
      await until('the red thread', async () => (await objects(app))[0].thread === 2);
      await settled(app);
      ok(await command(app, 'view.productPreview'), 'the final look');
      await until('the picture to be ready', () => app.ev(`[...document.querySelectorAll('.k-modal button:enabled')].some((e) => e.textContent.trim() === 'Export mock-up PNG')`), 30000);
      await app.press(/^Export mock-up PNG$/, 'button');
      const shown = picture((await saved(app, '.png')).bytes), at = shown.at('red');
      ok(Math.max(shown.width, shown.height) === 1600 && at > 0.25 && at < 0.75, `the red circle on the product (${shown.width} × ${shown.height}, red at ${at})`);
    },
  },
  {
    name: 'Files: a video of the sewing',
    async run(app) {
      await start(app);
      await addText(app, 'Kasnak');
      await app.press(/^Done$/);
      await settled(app);
      ok(await command(app, 'view.simulator'), 'the player');
      let note = '';
      for (const [format, withTitle] of [['mp4', true], ['gif', false], ['mp4', false]]) {
        await app.press(/^Export video…$/, '.k-sim-panel button');
        await sleep(1500); // it tries whether the device can make an MP4
        if (format === 'mp4' && !(await app.has(/^MP4$/, '.k-modal [role=radio]'))) {
          note = 'no MP4 on this device';
          await app.press(/^Cancel$/, '.k-modal-footer button');
          continue;
        }
        await app.press(new RegExp(`^${format}$`, 'i'), '.k-modal [role=radio]');
        await app.choose('.k-modal select[aria-label="Speed"]', /^×100$/);
        if (!withTitle) await app.press(/./, '.k-modal [role=switch]');
        const [, minutes, seconds] = (await app.text('.k-modal')).match(/about (\d+):(\d+) long/).map(Number);
        await app.press(/^Record$/, '.k-modal-footer button');
        await until('all pictures', () => app.ev(`(document.querySelector('.k-sim-recording progress')?.value ?? 1) === 1`), 240000);
        const { bytes } = await saved(app, `.${format}`); // the second MP4 is "… 2.mp4" or "… (1).mp4"
        writeFileSync(`${app.shots}-${withTitle ? 'title' : 'plain'}.${format}`, bytes);
        await until('the window to close', async () => !(await title(app)));
        // every picture is in the file, however slow the device is
        const time = 60 * minutes + seconds;
        let long = 0;
        if (format === 'mp4') long = bytes.readUInt32BE(bytes.indexOf('stsz') + 12) / 30;
        else for (let at = -1; (at = bytes.indexOf('21f90405', at + 1, 'hex')) > 0; ) long += bytes.readUInt16LE(at + 4) / 100;
        ok(Math.abs(long - time) < 1.5, `${format}: ${long} seconds, ${time} promised`);
        // the last one shows the whole word: as much room before it as after it (the app lets no page play a video)
        if (format === 'mp4' ? app.kind !== 'browser' : !(await app.ev(`typeof ImageDecoder !== 'undefined'`))) continue;
        const [from, to] = await app.ev(`(async () => {
          const data = Uint8Array.from(atob('${bytes.toString('base64')}'), (c) => c.charCodeAt(0));
          let last;
          if ('${format}' === 'gif') {
            const gif = new ImageDecoder({ type: 'image/gif', data });
            await gif.tracks.ready; await gif.completed;
            last = (await gif.decode({ frameIndex: gif.tracks.selectedTrack.frameCount - 1 })).image;
          } else {
            last = document.createElement('video');
            const next = (event) => new Promise((done, fail) => { last['on' + event] = done; last.onerror = () => fail(new Error('the video cannot be played')); });
            const loaded = next('loadeddata');
            last.muted = true;
            last.src = URL.createObjectURL(new Blob([data], { type: 'video/mp4' }));
            await loaded;
            const seeked = next('seeked'); last.currentTime = last.duration - 0.1; await seeked;
          }
          const g = Object.assign(document.createElement('canvas'), { width: 640, height: 360 }).getContext('2d');
          g.drawImage(last, 0, 0, 640, 360);
          const x = [];
          g.getImageData(0, 0, 640, 360).data.forEach((_, i, d) => { if (i % 4 === 0 && Math.max(d[i], d[i + 1], d[i + 2]) < 100) x.push((i / 4) % 640); });
          return [Math.min(...x), Math.max(...x)];
        })()`);
        ok(to - from > 60 && Math.abs(from + to - 640) < 16, `${format}: the whole word (from ${from} to ${to} of 640)`);
      }
      return note;
    },
  },
  {
    name: 'Files: my machine, my fabric, my threads and my shortcuts go out as files and come back',
    start: { files: [MY_THREADS] },
    async run(app) {
      await start(app);
      await panel(app);
      if (!(await app.ev(`!!document.querySelector('#k-fabric')`))) await app.press(/^Fabric/, '.k-properties button');
      await each(app, {
        machine: { save: /^Save as my machine$/, change: ['Needles', '6', 'needles'], list: /^My machines \(1\)/, back: /^Import machine…$/ },
        fabric: { save: /^Save as my fabric$/, change: ['Density factor', '1.2', 'spacing_factor'], list: /^My fabrics \(1\)/, back: /^Import fabric…$/ },
      }, async (what, { save, change: [field, value, key], list, back }) => {
        const inPanel = '.k-properties button', shown = () => words(app, `ul[aria-label="My ${what}s"] .k-mini-main`);
        const used = async () => (await design(app)).settings[`custom_${what}`];
        await app.press(save, inPanel);
        await fill(app, new RegExp(`^${field}$`), '.k-properties input:not([type=range])', value);
        await app.press(/^Save and use$/, inPanel);
        await app.press(list, inPanel);
        const [name, mine] = [await shown(), await used()];
        ok(name.includes('(mine)') && mine[key] === Number(value), `it is used (${name}, ${JSON.stringify(mine)})`);
        await app.press(new RegExp(`^Export .* as a \\.kas${what} file$`), inPanel);
        const file = await saved(app, `.kas${what}`);
        await app.press(new RegExp(`^Remove ${what} `), inPanel);
        await app.press(/^Undo/);
        await until('it to go', async () => !(await shown()) && !(await used()));
        await app.press(back, inPanel);
        await give(app, file.path);
        await app.press(list, inPanel);
        equal(await shown(), name, 'its name after coming back');
        await app.press(/^Use$/, inPanel);
        equal({ ...(await until('it to be used', used)), id: '' }, { ...mine, id: '' }, 'its values');
      }, 1);

      ok(await command(app, 'edit.threadCharts'), 'my threads');
      await app.press(/^Import chart…$/, '.k-modal button');
      await give(app, MY_THREADS);
      const mine = () => words(app, '.k-prod-chart-list li');
      await until('the chart', async () => /^my-threads · 3 threads/.test(await mine()));
      await app.press(/^Export my-threads as CSV$/, '.k-modal button');
      const csv = (await saved(app, '.csv')).bytes.toString('utf8').trim().split('\n');
      equal(csv.slice(1), ['Ada,101,Leaf,#0a7d33', 'Ada,102,"Rose, light",#f4a6b8', 'Ada,103,Gül kurusu,#b76e79'], 'the threads in the CSV file');
      await app.press(/^Close$/, '.k-modal button');

      ok(await command(app, 'help.customiseKeys'), 'my shortcuts');
      await fill(app, /^/, '.k-keys-search input', 'Duplicate');
      const keys = () => app.ev(`[...document.querySelectorAll('.k-keys-row')].find((e) => e.querySelector('dt').textContent.startsWith('Duplicate')).querySelector('dd').textContent.trim()`);
      const usual = await keys();
      await app.press(/^Remove the shortcuts of Duplicate$/, '.k-keys-row button');
      const none = await until('no shortcut', async () => { const now = await keys(); return now !== usual && now; });
      await app.press(/^Export…$/, '.k-modal-footer button');
      const { path } = await saved(app, 'kasnak-shortcuts.json');
      await app.press(/^Reset all$/, '.k-modal-footer button');
      await until('the usual shortcut', async () => (await keys()) === usual);
      await app.press(/^Import…$/, '.k-modal-footer button');
      await give(app, path);
      await until('the shortcuts of the file', async () => (await keys()) === none);
    },
  },
  {
    name: 'Files: my threads come back from a .kasthreads file',
    start: { files: [MY_THREADS] },
    upright: true,
    async run(app) {
      await start(app);
      ok(await command(app, 'edit.threadCharts'), 'my threads');
      const mine = () => words(app, '.k-prod-chart-list li');
      const bring = async (path) => { await app.press(/^Import chart…$/, '.k-modal button'); await give(app, path); await until('the three threads', async () => /^my-threads · 3 threads/.test(await mine())); };
      await bring(MY_THREADS);
      await app.press(/^Export my-threads as \.kasthreads$/, '.k-modal button');
      const file = await saved(app, '.kasthreads');
      await app.press(/^Delete my-threads$/, '.k-modal button');
      await until('the chart to go', async () => !(await mine()));
      await bring(file.path);
    },
  },
];
