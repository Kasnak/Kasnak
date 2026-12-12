// Kasnak QA (AGPL-3.0-or-later): hostile / odd inputs to the CLI. Every case must finish within its
// timeout with exit code 0, 1 or 2 and without "panicked" in the output.
//   node tests/qa/robustness.js            (scratch files: target-qa/out/robust/)
'use strict';
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const { spawnSync } = require('child_process');
const { encodePng } = require('./lib/raster');

const ROOT = path.resolve(__dirname, '..', '..');
const K = process.env.KASNAK || path.join(ROOT, 'target-qa', 'release', 'kasnak.exe');
const OUT = path.join(ROOT, 'target-qa', 'out', 'robust');
fs.mkdirSync(OUT, { recursive: true });
const W = (name, data) => { const p = path.join(OUT, name); fs.writeFileSync(p, data); return p; };
const o = (name) => path.join(OUT, name);

let seed = 12345;
const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };

const results = [];
function check(label, args, timeout = 60000) {
  const t0 = Date.now();
  const r = spawnSync(K, args, { encoding: 'utf8', timeout, maxBuffer: 64 << 20 });
  const ms = Date.now() - t0;
  const out = (r.stdout || '') + (r.stderr || '');
  let verdict = 'ok';
  if (r.error && r.error.code === 'ETIMEDOUT') verdict = 'HANG';
  else if (/panicked|RUST_BACKTRACE/.test(out)) verdict = 'PANIC';
  else if (r.status === null || ![0, 1, 2].includes(r.status)) verdict = 'CRASH(' + (r.status ?? r.signal) + ')';
  else if (r.status === 1 && !/^error:/m.test(out)) verdict = 'NOMSG';
  const res = { label, verdict, code: r.status, ms, msg: out.trim().split('\n').slice(-2).join(' | ').slice(0, 220) };
  results.push(res);
  if (verdict !== 'ok' || ms > 10000) console.log(JSON.stringify(res));
  return res;
}

// ---------------------------------------------------------------- SVG
const svg = (body, attrs = 'width="100mm" height="100mm" viewBox="0 0 100 100"') => `<svg xmlns="http://www.w3.org/2000/svg" ${attrs}>${body}</svg>`;
const svgCases = {
  empty_file: '',
  empty_svg: svg(''),
  not_xml: 'hello world',
  text_only: svg('<text x="10" y="10">Hi</text>'),
  zero_size: svg('<rect width="0" height="0"/>'),
  point_path: svg('<path d="M 10 10 Z" fill="red"/>'),
  line_no_stroke: svg('<line x1="0" y1="0" x2="10" y2="10"/>'),
  huge_dims: svg('<rect width="1e9" height="1e9" fill="red"/>', 'width="1e9mm" height="1e9mm" viewBox="0 0 1e9 1e9"'),
  tiny_dims: svg('<rect width="1e-9" height="1e-9" fill="red"/>', 'width="1e-9mm" height="1e-9mm" viewBox="0 0 1e-9 1e-9"'),
  nan_coords: svg('<path d="M 0 0 L NaN 10 L 10 10 Z" fill="red"/>'),
  huge_coords: svg('<path d="M 0 0 L 1e300 10 L 10 1e300 Z" fill="red"/>'),
  self_intersect: svg('<path d="M 0 0 L 50 50 L 50 0 L 0 50 Z" fill="red"/>'),
  degenerate_line_fill: svg('<path d="M 0 0 L 50 50 L 100 100 Z" fill="red"/>'),
  deep_nesting: svg('<g>'.repeat(5000) + '<rect width="10" height="10" fill="red"/>' + '</g>'.repeat(5000)),
  use_bomb: svg('<defs><rect id="a0" width="1" height="1" fill="red"/>' + Array.from({ length: 12 }, (_, i) => `<g id="a${i + 1}">` + `<use href="#a${i}"/>`.repeat(10) + '</g>').join('') + '</defs><use href="#a12"/>'),
  entity_bomb: '<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;"><!ENTITY e "&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;"><!ENTITY f "&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;"><!ENTITY g "&f;&f;&f;&f;&f;&f;&f;&f;&f;&f;">]>' + svg('<title>&g;</title><rect width="10" height="10" fill="red"/>'),
  external_entity: '<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY x SYSTEM "file:///C:/Windows/win.ini">]>' + svg('<title>&x;</title><rect width="10" height="10" fill="red"/>'),
  many_shapes: svg(Array.from({ length: 25000 }, (_, i) => `<rect x="${(i % 160) * 0.6}" y="${Math.floor(i / 160) * 0.6}" width="0.5" height="0.5" fill="#${(i * 2654435761 >>> 8 & 0xffffff).toString(16).padStart(6, '0')}"/>`).join('')),
  many_colors: svg(Array.from({ length: 300 }, (_, i) => `<rect x="${(i % 20) * 5}" y="${Math.floor(i / 20) * 5}" width="4" height="4" fill="#${(i * 2654435761 >>> 8 & 0xffffff).toString(16).padStart(6, '0')}"/>`).join('')),
  huge_stroke: svg('<line x1="0" y1="50" x2="100" y2="50" stroke="red" stroke-width="1000"/>'),
  big_circle_1m: svg('<circle cx="0" cy="0" r="500000" fill="red"/>', 'width="1000000mm" height="1000000mm" viewBox="-500000 -500000 1000000 1000000"'),
  dense_path: svg('<path fill="red" d="M 0 0 ' + Array.from({ length: 200000 }, (_, i) => `L ${50 + 49 * Math.cos(i * 0.7)} ${50 + 49 * Math.sin(i * 1.3)}`).join(' ') + ' Z"/>'),
};
const SKIP = (process.env.QA_SKIP || '').split(',');
if (!SKIP.includes('svg')) for (const [n, s] of Object.entries(svgCases)) {
  const p = W(`svg_${n}.svg`, s);
  check(`svg ${n} stitch`, ['--quiet', 'stitch', p, '-o', o(`svg_${n}.vp3`)], 120000);
}
check('svg non-utf8', ['--quiet', 'stitch', W('svg_latin1.svg', Buffer.from([0x3c, 0x73, 0x76, 0x67, 0xe9, 0xff, 0x3e])), '-o', o('x.vp3')]);
check('svg width 0', ['--quiet', 'stitch', path.join(ROOT, 'tests/samples/svg/units_mm.svg'), '-o', o('w0.vp3'), '--width', '0']);
check('svg width -5', ['--quiet', 'stitch', path.join(ROOT, 'tests/samples/svg/units_mm.svg'), '-o', o('w0.vp3'), '--width', '-5']);
check('svg width nan', ['--quiet', 'stitch', path.join(ROOT, 'tests/samples/svg/units_mm.svg'), '-o', o('w0.vp3'), '--width', 'NaN']);
check('svg width 1e9', ['--quiet', 'stitch', path.join(ROOT, 'tests/samples/svg/units_mm.svg'), '-o', o('w1e9.vp3'), '--width', '1e9'], 120000);
check('svg width 0.001', ['--quiet', 'stitch', path.join(ROOT, 'tests/samples/svg/units_mm.svg'), '-o', o('wtiny.vp3'), '--width', '0.001']);

// ---------------------------------------------------------------- machine files: truncation, bit flips, random
if (!SKIP.includes('machine')) for (const f of ['dst', 'exp', 'jef', 'pes', 'vp3']) {
  const orig = fs.readFileSync(path.join(ROOT, `tests/samples/machine/kasnak-sample.${f}`));
  check(`${f} empty`, ['--quiet', 'info', W(`empty.${f}`, Buffer.alloc(0))]);
  for (const cut of [1, 7, 20, 100, 511, 512, 513, Math.floor(orig.length / 2), orig.length - 1]) {
    check(`${f} truncated ${cut}`, ['--quiet', 'convert', W(`trunc${cut}.${f}`, orig.slice(0, cut)), o(`trunc_out.${f === 'dst' ? 'jef' : 'dst'}`)]);
  }
  for (let k = 0; k < 60; k++) {
    const b = Buffer.from(orig);
    const flips = 1 + Math.floor(rnd() * 8);
    for (let j = 0; j < flips; j++) { const pos = Math.floor(rnd() * b.length); b[pos] = rnd() < 0.5 ? b[pos] ^ (1 << Math.floor(rnd() * 8)) : Math.floor(rnd() * 256); }
    const p = W(`flip_${f}_${k}.${f}`, b);
    const r1 = check(`${f} flipped #${k} info`, ['--quiet', 'info', p]);
    if (k % 6 === 0) check(`${f} flipped #${k} preview`, ['--quiet', 'preview', p, '-o', o('flip.png'), '--size', '200']);
    if (k % 6 === 1) check(`${f} flipped #${k} convert`, ['--quiet', 'convert', p, o(`flip_out.${f === 'vp3' ? 'pes' : 'vp3'}`)]);
    if (r1.verdict !== 'ok') fs.copyFileSync(p, path.join(OUT, `FAIL_flip_${f}_${k}.${f}`));
  }
  const rand = Buffer.alloc(4096); for (let i = 0; i < rand.length; i++) rand[i] = Math.floor(rnd() * 256);
  check(`${f} random bytes`, ['--quiet', 'info', W(`random.${f}`, rand)]);
}
// header fields with absurd values
if (!SKIP.includes('headers')) {
  const jef = Buffer.from(fs.readFileSync(path.join(ROOT, 'tests/samples/machine/kasnak-sample.jef')));
  const j2 = Buffer.from(jef); j2.writeUInt32LE(0xffffffff, 0x18); check('jef colors=0xffffffff', ['--quiet', 'info', W('jef_colors.jef', j2)]);
  const j3 = Buffer.from(jef); j3.writeUInt32LE(0x7ffffff0, 0); check('jef stitch offset huge', ['--quiet', 'info', W('jef_off.jef', j3)]);
  const pes = Buffer.from(fs.readFileSync(path.join(ROOT, 'tests/samples/machine/kasnak-sample.pes')));
  const p2 = Buffer.from(pes); p2.writeUInt32LE(0xfffffff0, 8); check('pes pec offset huge', ['--quiet', 'info', W('pes_off.pes', p2)]);
  const p3 = Buffer.from(pes); p3[22 + 48] = 0xfe; check('pes 255 colours', ['--quiet', 'info', W('pes_cols.pes', p3)]);
  const vp3 = Buffer.from(fs.readFileSync(path.join(ROOT, 'tests/samples/machine/kasnak-sample.vp3')));
  for (let i = 0; i + 4 < vp3.length; i += 7) { const v = Buffer.from(vp3); v.writeUInt32BE(0xffffffff, i); const r = check(`vp3 u32 ff at ${i}`, ['--quiet', 'info', W(`vp3_ff_${i}.vp3`, v)]); if (r.verdict !== 'ok') fs.copyFileSync(path.join(OUT, `vp3_ff_${i}.vp3`), path.join(OUT, `FAIL_vp3_ff_${i}.vp3`)); }
  // DST with millions of records (big but valid): 3 MB of tiny stitches
  const n = 1000000, d = Buffer.alloc(512 + 3 * n + 3, 0x20);
  d.write('LA:big             \rST:' + String(n).padStart(7) + '\r', 0, 'latin1');
  for (let i = 0; i < n; i++) { const q = 512 + 3 * i; d[q] = i % 2 ? 0x01 : 0x02; d[q + 1] = 0; d[q + 2] = 0x03; }
  d[512 + 3 * n] = 0; d[512 + 3 * n + 1] = 0; d[512 + 3 * n + 2] = 0xf3;
  check('dst 1M records info', ['--quiet', 'info', W('big.dst', d)], 120000);
  check('dst 1M records convert vp3', ['--quiet', 'convert', path.join(OUT, 'big.dst'), o('big.vp3')], 120000);
  check('dst 1M records preview', ['--quiet', 'preview', path.join(OUT, 'big.dst'), '-o', o('big.png')], 120000);
  check('wrong extension (png named .dst)', ['--quiet', 'info', W('img.dst', fs.readFileSync(path.join(ROOT, 'tests/samples/images/red_circle.png')))]);
}

// ---------------------------------------------------------------- text
const textCases = [
  ['empty', ''], ['spaces', '   '], ['newlines', '\\n\\n'], ['emoji', '😀🎉 hi'], ['cjk', '漢字テスト'], ['rtl', 'שלום عربي'],
  ['combining', 'e\u0301\u0301\u0301\u0301'], ['zero_width', '\u200b\u200d'], ['control', 'a\u0007b\u001bc'], ['long_10001', 'x'.repeat(10001)],
  ['long_3000', 'Kasnak '.repeat(430)], ['box_chars', 'Æ©®ł'], ['tab', 'a\tb'],
];
for (const [n, t] of textCases) check(`text ${n}`, ['--quiet', 'text', t, '-o', o(`text_${n}.vp3`)], 120000);
for (const h of ['0', '-1', '1e-9', '0.1', '1', '2000', '2001', '1e300', 'inf', 'NaN']) check(`text height ${h}`, ['--quiet', 'text', 'Abc', '-o', o('th.vp3'), '--height', h], 120000);
check('text unknown font', ['--quiet', 'text', 'Abc', '-o', o('tf.vp3'), '--font', 'NoSuchFont123']);
check('text system font Arial', ['--quiet', 'text', 'Abc Ağ', '-o', o('arial.vp3'), '--font', 'Arial']);
check('text system font Wingdings', ['--quiet', 'text', 'Abc', '-o', o('wing.vp3'), '--font', 'Wingdings']);
check('text system font Segoe UI Emoji', ['--quiet', 'text', '😀', '-o', o('emoji.vp3'), '--font', 'Segoe UI Emoji']);
for (const s of ['satin', 'fill', 'run']) check(`text Arial ${s}`, ['--quiet', 'text', 'Hello', '-o', o(`arial_${s}.vp3`), '--font', 'Arial', '--stitch', s, '--height', '20']);

// ---------------------------------------------------------------- digitize
const img = (w, h, f) => { const b = Buffer.alloc(w * h * 3); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const c = f(x, y); b[(y * w + x) * 3] = c[0]; b[(y * w + x) * 3 + 1] = c[1]; b[(y * w + x) * 3 + 2] = c[2]; } return encodePng(w, h, b); };
const red = path.join(ROOT, 'tests/samples/images/red_circle.png');
check('digitize colors 0', ['--quiet', 'digitize', red, '-o', o('d.vp3'), '--colors', '0']);
check('digitize colors 1000', ['--quiet', 'digitize', path.join(ROOT, 'tests/samples/images/complex_logo.jpg'), '-o', o('d1000.vp3'), '--colors', '1000'], 120000);
check('digitize width 0', ['--quiet', 'digitize', red, '-o', o('d.vp3'), '--width', '0']);
check('digitize width 0.5', ['--quiet', 'digitize', red, '-o', o('dw05.vp3'), '--width', '0.5']);
check('digitize width 5000', ['--quiet', 'digitize', red, '-o', o('dw5000.vp3'), '--width', '5000'], 120000);
check('digitize detail 99', ['--quiet', 'digitize', red, '-o', o('dd.vp3'), '--detail', '99']);
check('digitize 1x1 png', ['--quiet', 'digitize', W('one.png', img(1, 1, () => [255, 0, 0])), '-o', o('one.vp3')]);
check('digitize blank white', ['--quiet', 'digitize', W('white.png', img(200, 200, () => [255, 255, 255])), '-o', o('white.vp3')]);
check('digitize blank white keep-bg', ['--quiet', 'digitize', path.join(OUT, 'white.png'), '-o', o('white_kb.vp3'), '--keep-background']);
check('digitize noise', ['--quiet', 'digitize', W('noise.png', img(400, 400, () => [rnd() * 255, rnd() * 255, rnd() * 255].map(Math.floor))), '-o', o('noise.vp3'), '--colors', '12'], 120000);
check('digitize stripes 1px', ['--quiet', 'digitize', W('stripes.png', img(300, 300, (x) => (x % 2 ? [0, 0, 0] : [255, 0, 0]))), '-o', o('stripes.vp3')], 120000);
check('digitize checker', ['--quiet', 'digitize', W('checker.png', img(512, 512, (x, y) => ((x >> 3) + (y >> 3)) % 2 ? [0, 0, 200] : [255, 200, 0])), '-o', o('checker.vp3'), '--keep-background'], 120000);
check('digitize truncated png', ['--quiet', 'digitize', W('trunc.png', fs.readFileSync(red).slice(0, 200)), '-o', o('t.vp3')]);
check('digitize text file', ['--quiet', 'digitize', W('notimg.png', 'not an image'), '-o', o('t.vp3')]);
{
  // PNG header claiming 60000 x 60000
  const b = Buffer.from(fs.readFileSync(red)); b.writeUInt32BE(60000, 16); b.writeUInt32BE(60000, 20);
  check('digitize png huge header', ['--quiet', 'digitize', W('hugehdr.png', b), '-o', o('t.vp3')]);
}

// ---------------------------------------------------------------- .kas
const design = (objects, extra = {}) => JSON.stringify({ meta: { name: 'r' }, palette: [{ color: '#ff0000', name: 'Red' }], objects, ...extra });
const rect = { type: 'path', path: { subpaths: [{ nodes: [{ p: { x: 0, y: 0 } }, { p: { x: 20, y: 0 } }, { p: { x: 20, y: 20 } }, { p: { x: 0, y: 20 } }], closed: true }] } };
const obj = (stitch, shape = rect, more = {}) => ({ id: '00000000-0000-4000-8000-' + String(Math.floor(rnd() * 1e12)).padStart(12, '0'), thread: 0, shape, stitch, ...more });
const kasCases = {
  garbage: 'PK\u0003\u0004garbage',
  empty_json: '{}',
  null_json: 'null',
  no_objects: design([]),
  fill_spacing_0: design([obj({ type: 'fill', spacing: 0 })]),
  fill_spacing_neg: design([obj({ type: 'fill', spacing: -1, stitch_length: -5 })]),
  fill_spacing_tiny: design([obj({ type: 'fill', spacing: 1e-9 })]),
  fill_spacing_huge: design([obj({ type: 'fill', spacing: 1e9, stitch_length: 1e9 })]),
  fill_stagger_0: design([obj({ type: 'fill', stagger: 0 })]),
  satin_width_0: design([obj({ type: 'satin', width: 0 }, { type: 'path', path: { subpaths: [{ nodes: [{ p: { x: 0, y: 0 } }, { p: { x: 20, y: 0 } }], closed: false }] } })]),
  satin_width_1e6: design([obj({ type: 'satin', width: 1e6 }, { type: 'path', path: { subpaths: [{ nodes: [{ p: { x: 0, y: 0 } }, { p: { x: 20, y: 0 } }], closed: false }] } })]),
  satin_loop_width_huge: design([obj({ type: 'satin', width: 100, centre_line: true })]),
  contour_spacing_tiny: design([obj({ type: 'contour', spacing: 1e-6 })]),
  run_length_0: design([obj({ type: 'run', length: 0, repeats: 255 })]),
  huge_coords: design([obj({ type: 'fill' }, { type: 'path', path: { subpaths: [{ nodes: [{ p: { x: 0, y: 0 } }, { p: { x: 1e7, y: 0 } }, { p: { x: 1e7, y: 1e7 } }], closed: true }] } })]),
  big_but_valid_2m: design([obj({ type: 'fill' }, { type: 'path', path: { subpaths: [{ nodes: [{ p: { x: -1000, y: -1000 } }, { p: { x: 1000, y: -1000 } }, { p: { x: 1000, y: 1000 } }, { p: { x: -1000, y: 1000 } }], closed: true }] } })]),
  empty_path_fill: design([obj({ type: 'fill' }, { type: 'path', path: { subpaths: [] } })]),
  single_node: design([obj({ type: 'satin' }, { type: 'path', path: { subpaths: [{ nodes: [{ p: { x: 1, y: 1 } }], closed: true }] } })]),
  manual_no_points: design([obj({ type: 'manual' }, { type: 'points', points: [] })]),
  imported_no_stitches: design([obj({ type: 'imported' }, { type: 'stitches', stitches: [] })]),
  column_mismatch: design([obj({ type: 'satin' }, { type: 'column', rail_a: { subpaths: [{ nodes: [{ p: { x: 0, y: 0 } }, { p: { x: 10, y: 0 } }] }] }, rail_b: { subpaths: [] }, rungs: [] })]),
  thread_out_of_range: design([obj({ type: 'fill' }, rect, { thread: 99 })]),
  transform_singular: design([obj({ type: 'fill' }, rect, { transform: [0, 0, 0, 0, 0, 0] })]),
  transform_huge: design([obj({ type: 'fill' }, rect, { transform: [1e6, 0, 0, 1e6, 0, 0] })]),
  text_height_0: design([obj({ type: 'satin' }, { type: 'text', text: 'Abc', height_mm: 0 })]),
  text_arc_radius_0: design([obj({ type: 'satin' }, { type: 'text', text: 'Abc', baseline: { type: 'arc', radius: 0 } })]),
  text_circle_neg: design([obj({ type: 'satin' }, { type: 'text', text: 'Abc', baseline: { type: 'circle', radius: -5 } })]),
  text_path_empty: design([obj({ type: 'satin' }, { type: 'text', text: 'Abc', baseline: { type: 'path', path: { subpaths: [] } } })]),
  text_weight_100: design([obj({ type: 'satin' }, { type: 'text', text: 'Abc', weight: 100 })]),
  text_embedded_font: design([obj({ type: 'satin' }, { type: 'text', text: 'Abc', font: { source: 'embedded', asset: 'x.ttf' } })]),
  unknown_machine: design([obj({ type: 'fill' })], { settings: { machine: 'nope', fabric: 'nope', hoop: 'nope' } }),
  travel_threshold_neg: design([obj({ type: 'fill' }), obj({ type: 'fill' })], { settings: { travel_threshold: -5, trim_threshold: -1 } }),
  underlay_manual_many: design([obj({ type: 'fill' }, rect, { underlay: { mode: 'manual', layers: Array.from({ length: 50 }, () => ({ kind: 'tatami', spacing: 0, inset: -100 })) } })]),
  locks_absurd: design([obj({ type: 'fill' }, rect, { locks: { tie_in: true, tie_off: true, style: 'triangle', length: 1e9, count: 255 } })]),
  many_objects: design(Array.from({ length: 3000 }, (_, i) => obj({ type: 'run' }, { type: 'path', path: { subpaths: [{ nodes: [{ p: { x: (i % 60) * 2, y: Math.floor(i / 60) * 2 } }, { p: { x: (i % 60) * 2 + 1, y: Math.floor(i / 60) * 2 } }], closed: false }] } }))),
};
for (const [n, s] of Object.entries(kasCases)) {
  const p = W(`kas_${n}.kas`, s);
  check(`kas ${n} stitch`, ['--quiet', 'stitch', p, '-o', o(`kas_${n}.pes`)], 120000);
  check(`kas ${n} info`, ['--quiet', 'info', p], 120000);
}

// ---------------------------------------------------------------- CLI misc
check('unknown output ext', ['--quiet', 'stitch', path.join(ROOT, 'tests/samples/svg/units_mm.svg'), '-o', o('x.xyz')]);
check('output dir missing', ['--quiet', 'stitch', path.join(ROOT, 'tests/samples/svg/units_mm.svg'), '-o', o('no/such/dir/x.vp3')]);
check('missing input', ['--quiet', 'info', o('does_not_exist.vp3')]);
check('preview size 0', ['--quiet', 'preview', path.join(ROOT, 'tests/samples/svg/units_mm.svg'), '-o', o('p0.png'), '--size', '0']);
check('preview size 100000', ['--quiet', 'preview', path.join(ROOT, 'tests/samples/svg/units_mm.svg'), '-o', o('pbig.png'), '--size', '100000'], 120000);
check('convert to same format', ['--quiet', 'convert', path.join(ROOT, 'tests/samples/machine/kasnak-sample.dst'), o('same.dst')]);
check('convert svg input', ['--quiet', 'convert', path.join(ROOT, 'tests/samples/svg/units_mm.svg'), o('svg.dst')]);
check('hoop for wrong machine', ['--quiet', 'info', path.join(ROOT, 'tests/samples/machine/kasnak-sample.dst'), '--hoop', 'sq14']);

fs.writeFileSync(path.join(OUT, 'robustness.json'), JSON.stringify(results, null, 1));
const bad = results.filter((r) => r.verdict !== 'ok');
console.log(`\n${results.length} cases, ${bad.length} not ok; slowest:`, results.sort((a, b) => b.ms - a.ms).slice(0, 5).map((r) => `${r.label} ${r.ms}ms`).join('; '));
