// Kasnak QA (AGPL-3.0-or-later): end-to-end timing of a ~100k-stitch design through the CLI.
// Writes tests/qa/designs/perf_100k.kas (12 x 12 grid of filled discs with satin border loops,
// 5 colours) and times info / stitch to every format / preview / convert.
//   node tests/qa/perf.js
'use strict';
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { spawnSync } = require('child_process');

const ROOT = path.resolve(__dirname, '..', '..');
const K = process.env.KASNAK || path.join(ROOT, 'target-qa', 'release', 'kasnak.exe');
const OUT = path.join(ROOT, 'target-qa', 'out', 'perf');
fs.mkdirSync(OUT, { recursive: true });

const circle = (cx, cy, r, n = 96) => Array.from({ length: n }, (_, i) => ({ p: { x: +(cx + r * Math.cos((2 * Math.PI * i) / n)).toFixed(3), y: +(cy + r * Math.sin((2 * Math.PI * i) / n)).toFixed(3) } }));
const objects = [];
const N = 13, step = 22, r = 10;
for (let i = 0; i < N; i++) for (let j = 0; j < N; j++) {
  const cx = (i - (N - 1) / 2) * step, cy = (j - (N - 1) / 2) * step;
  const shape = { type: 'path', path: { subpaths: [{ nodes: circle(cx, cy, r), closed: true }] } };
  objects.push({ id: crypto.randomUUID(), name: `disc ${i},${j}`, thread: i % 4, shape, stitch: { type: 'fill', angle_deg: 30 + 10 * i }, underlay: { mode: 'auto' } });
  objects.push({ id: crypto.randomUUID(), name: `border ${i},${j}`, thread: 4, shape, stitch: { type: 'satin', width: 2.5, centre_line: true }, underlay: { mode: 'auto' } });
}
objects.sort((a, b) => a.thread - b.thread);
const design = { meta: { name: 'perf 100k' }, settings: { machine: 'generic-dst' }, palette: ['#c8102e', '#0047ab', '#ffcd00', '#009b48', '#1b1b1b'].map((c) => ({ color: c, name: c })), objects };
const src = path.join(__dirname, 'designs', 'perf_100k.kas');
fs.writeFileSync(src, JSON.stringify(design));

function time(label, args) {
  const t0 = process.hrtime.bigint();
  const r = spawnSync(K, args, { encoding: 'utf8', timeout: 300000 });
  const ms = Number(process.hrtime.bigint() - t0) / 1e6;
  console.log(`${label.padEnd(28)} ${ms.toFixed(0).padStart(6)} ms  exit ${r.status}  ${(r.stdout || '').split('\n')[1] || (r.stderr || '').trim().slice(0, 120)}`);
  return r;
}
const info = time('info --json', ['info', src, '--json']);
try { const j = JSON.parse(info.stdout); console.log('stats', JSON.stringify(j.stats), 'warnings', j.warnings.map((w) => w.code).join(',')); } catch { /* */ }
for (const f of ['dst', 'vp3', 'pes', 'jef', 'exp', 'kas']) time(`stitch -> ${f}`, ['stitch', src, '-o', path.join(OUT, `perf.${f}`)]);
time('preview 2400 realistic', ['--quiet', 'preview', src, '-o', path.join(OUT, 'perf.png'), '--size', '2400']);
time('preview 2400 flat', ['--quiet', 'preview', src, '-o', path.join(OUT, 'perf_flat.png'), '--size', '2400', '--flat']);
time('convert dst -> vp3', ['convert', path.join(OUT, 'perf.dst'), path.join(OUT, 'perf_conv.vp3')]);
time('info on .vp3', ['--quiet', 'info', path.join(OUT, 'perf.vp3')]);
time('reopen .kas info', ['--quiet', 'info', path.join(OUT, 'perf.kas')]);
