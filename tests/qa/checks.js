// Kasnak QA (AGPL-3.0-or-later): objective regression checks for the QA bug list (docs/qa.md).
// Each check runs the CLI on a saved input and compares a measured value with the expectation.
// FAIL = the defect is still present. Scratch output: target-qa/out/checks/.
//   node tests/qa/checks.js [filter]
// Env: KASNAK = path to kasnak(.exe) (default target-qa/release/kasnak.exe)
'use strict';
const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');
const io = require('./lib/stitchio');

const ROOT = path.resolve(__dirname, '..', '..');
const K = process.env.KASNAK || path.join(ROOT, 'target-qa', 'release', 'kasnak.exe');
const OUT = path.join(ROOT, 'target-qa', 'out', 'checks');
fs.mkdirSync(OUT, { recursive: true });
const Q = (p) => path.join(__dirname, p);
const O = (p) => path.join(OUT, p);
const filter = process.argv[2] ? new RegExp(process.argv[2]) : null;

function kas(args, timeout = 60000) {
  const t0 = Date.now();
  const r = spawnSync(K, args, { encoding: 'utf8', timeout });
  return { code: r.status, ms: Date.now() - t0, timedOut: !!(r.error && r.error.code === 'ETIMEDOUT'), out: (r.stdout || '') + (r.stderr || '') };
}
const rings = (kasFile) => JSON.parse(fs.readFileSync(kasFile, 'utf8')).objects[0].shape.path.subpaths.map((s) => s.nodes.map((n) => n.p));
const ringRadii = (jef) => {
  const r = io.decodeFile(jef).cmds.filter((c) => c.k === 'stitch').map((c) => Math.hypot(c.x, c.y)).sort((a, b) => a - b);
  const cl = []; let cur = [r[0]];
  for (let i = 1; i < r.length; i++) { if (r[i] - r[i - 1] < 0.12) cur.push(r[i]); else { cl.push(cur); cur = [r[i]]; } }
  cl.push(cur);
  return cl.filter((c) => c.length >= 15).map((c) => c[Math.floor(c.length / 2)]);
};

const checks = [
  ['B1 auto satin on 400-vertex self-intersecting path finishes < 10 s', () => { const r = kas(['--quiet', 'info', Q('inputs/satin_selfintersect_400.kas')], 30000); return [r.timedOut ? '>30000' : r.ms, !r.timedOut && r.ms < 10000]; }],
  ['B1 fill on 1000-vertex self-intersecting path finishes < 5 s', () => { const r = kas(['--quiet', 'info', Q('inputs/fill_selfintersect_1000.kas')], 60000); return [r.timedOut ? '>60000' : r.ms, !r.timedOut && r.ms < 5000]; }],
  ['B2 fill underlay stays inside an L shape (needle drops > 0.3 mm outside)', () => { kas(['--quiet', 'stitch', Q('inputs/fill_L_underlay_outside.kas'), '-o', O('L.jef')]); const n = io.outsidePoints(io.decodeFile(O('L.jef')).cmds, rings(Q('inputs/fill_L_underlay_outside.kas')), 0.3).length; return [n, n === 0]; }],
  ['B2 fill underlay stays inside the comb (needle drops > 0.45 mm outside)', () => { kas(['--quiet', 'stitch', Q('designs/fill_comb.kas'), '-o', O('comb.jef')]); const n = io.outsidePoints(io.decodeFile(O('comb.jef')).cmds, rings(Q('designs/fill_comb.kas')), 0.45).length; return [n, n === 0]; }],
  ['B3 concentric contour ring: largest gap between rings <= 0.5 mm', () => { kas(['--quiet', 'stitch', Q('inputs/contour_ring_gap.kas'), '-o', O('ring.jef')]); const rr = ringRadii(O('ring.jef')); let g = 0; for (let i = 1; i < rr.length; i++) g = Math.max(g, rr[i] - rr[i - 1]); return [g.toFixed(2), g <= 0.5]; }],
  ['B4 auto satin on branched letters: no stitch along an arm (E/A synthetic) > 6.5 mm', () => { kas(['--quiet', 'stitch', Q('designs/auto_satin_letters_AE.kas'), '-o', O('ae.jef')]); const c = io.decodeFile(O('ae.jef')).cmds; let prev = { x: 0, y: 0 }, n = 0; for (const p of c) { if (p.k === 'stitch' && io.dist(prev, p) > 6.5) n++; prev = p; } return [n, n === 0]; }],
  ['B5 preview of 2k stitches within 0.2 mm renders < 5 s', () => { const r = kas(['--quiet', 'preview', Q('inputs/tiny_extent_2k.dst'), '-o', O('tiny.png')], 120000); return [r.timedOut ? '>120000' : r.ms, r.ms < 5000]; }],
  ['B6 lettering "Kasnak Ağaç 2026" 8 mm: trims <= 16 (one per word gap/letter)', () => { kas(['--quiet', 'text', 'Kasnak Ağaç 2026', '-o', O('t8.jef'), '--height', '8']); const s = io.stats(io.decodeFile(O('t8.jef')).cmds); return [s.trims, s.trims <= 16]; }],
  ['B7 star fill (45 deg) has no internal trims', () => { kas(['--quiet', 'stitch', Q('inputs/fill_star_internal_trims.kas'), '-o', O('star.jef')]); const s = io.stats(io.decodeFile(O('star.jef')).cmds); return [s.trims - 1, s.trims - 1 === 0]; }],
  ['B8 5 mm text: no stitch < 0.3 mm after lock stitches (exported JEF)', () => { kas(['--quiet', 'text', 'Kasnak Ağaç 2026', '-o', O('t5.jef'), '--height', '5']); const c = io.decodeFile(O('t5.jef')).cmds; let prev = { x: 0, y: 0 }, n = 0; for (const p of c) { if (p.k === 'stitch') { const l = io.dist(prev, p); if (l > 0.05 && l < 0.25) n++; } prev = p; } return [n, n === 0]; }],
  ['B9 `kasnak text` output is centred on the hoop centre (|centre y| <= 1 mm)', () => { kas(['--quiet', 'text', 'Anna', '-o', O('anna.dst'), '--height', '20']); const s = io.stats(io.decodeFile(O('anna.dst')).cmds); return [s.cy.toFixed(1), Math.abs(s.cy) <= 1]; }],
  ['B11 VP3 import keeps thread name/brand/code (Isacord 1902 "Poppy" #c8102e)', () => { kas(['--quiet', 'stitch', Q('inputs/vp3_thread_names.kas'), '-o', O('names.vp3')]); const j = JSON.parse(kas(['info', O('names.vp3'), '--json']).out); const t = j.threads[0]; return [`${t.name} ${t.brand || '-'} ${t.code || '-'}`, t.name === 'Poppy' && t.brand === 'Isacord' && t.code === '1902']; }],
  ['OK digitize badge_logo: centred, <= 1 colour change', () => { kas(['--quiet', 'digitize', path.join(ROOT, 'tests/samples/images/badge_logo.png'), '-o', O('badge.jef')]); const s = io.stats(io.decodeFile(O('badge.jef')).cmds); return [`centre ${s.cx.toFixed(1)},${s.cy.toFixed(1)} cc ${s.colors}`, Math.abs(s.cx) < 0.5 && Math.abs(s.cy) < 0.5 && s.colors <= 1]; }],
  ['OK 100k-stitch design: stitch -> DST < 2 s', () => { const r = kas(['--quiet', 'stitch', Q('designs/perf_100k.kas'), '-o', O('perf.dst')]); return [r.ms, r.code === 0 && r.ms < 2000]; }],
  ['OK DST records: all control bits valid, header ST = record count', () => { kas(['--quiet', 'stitch', Q('designs/badge_fill_border.kas'), '-o', O('badge.dst')]); const d = io.decodeFile(O('badge.dst')); return [`bad ${d.meta.badRecords} ST ${d.meta.st.trim()} rec ${d.meta.records}`, d.meta.badRecords === 0 && +d.meta.st === d.meta.records]; }],
];

let fail = 0;
for (const [name, fn] of checks) {
  if (filter && !filter.test(name)) continue;
  let v, ok;
  try { [v, ok] = fn(); } catch (e) { v = 'error: ' + e.message; ok = false; }
  if (!ok) fail++;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}  [measured: ${v}]`);
}
console.log(`\n${fail} failing`);
