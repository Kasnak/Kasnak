// Kasnak QA (AGPL-3.0-or-later): machine-format round trips through the CLI.
// For each source design: stitch -> every format, `info --json` on the result, then convert every
// format to every other format and compare counts / size / centre / colours.
//   node tests/qa/formats_roundtrip.js        (outputs: target-qa/out/formats/)
'use strict';
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');
const io = require('./lib/stitchio');

const ROOT = path.resolve(__dirname, '..', '..');
const K = process.env.KASNAK || path.join(ROOT, 'target-qa', 'release', 'kasnak.exe');
const OUT = path.join(ROOT, 'target-qa', 'out', 'formats');
fs.mkdirSync(OUT, { recursive: true });
const FORMATS = ['dst', 'exp', 'jef', 'pes', 'vp3'];

function run(args) {
  try { return { ok: true, out: execFileSync(K, args, { encoding: 'utf8', timeout: 120000, stdio: ['ignore', 'pipe', 'pipe'] }) }; }
  catch (e) { return { ok: false, out: String(e.stdout || '') + String(e.stderr || '') }; }
}
function info(file) {
  const r = run(['info', file, '--json']);
  if (!r.ok) return { error: r.out.trim() };
  const j = JSON.parse(r.out);
  return { st: j.stats.stitch_count, trims: j.stats.trim_count, cc: j.stats.color_changes, stops: j.stats.stops, threads: j.stats.thread_count,
    w: +j.stats.width_mm.toFixed(1), h: +j.stats.height_mm.toFixed(1), colors: j.threads.map((t) => t.color).join(' '), warn: j.warnings.map((w) => w.code).join(',') };
}

const sources = (process.argv[2] ? process.argv[2].split(',') : [
  'tests/qa/designs/badge_fill_border.kas', 'tests/qa/designs/plan_alternating_colors.kas', 'tests/qa/designs/fill_circle150.kas',
  'tests/qa/designs/text_arc_kasnak-sans.kas', 'tests/qa/designs/applique_circle.kas', 'tests/qa/designs/run_spiral.kas',
]).map((p) => path.join(ROOT, p));

const report = [];
for (const src of sources) {
  const name = path.basename(src, '.kas');
  const base = info(src);
  console.log(`\n## ${name}  design: ${JSON.stringify(base)}`);
  for (const f of FORMATS) {
    const file = path.join(OUT, `${name}.${f}`);
    const r = run(['--quiet', 'stitch', src, '-o', file]);
    if (!r.ok) { console.log(f, 'WRITE FAILED', r.out.trim()); report.push({ name, f, error: r.out.trim() }); continue; }
    const back = info(file);
    let extra = '';
    if (['dst', 'jef', 'exp'].includes(f)) {
      const d = io.decodeFile(file);
      const s = io.stats(d.cmds);
      extra = ` | qa-decoder: st=${s.stitches} trims=${s.trims} colors=${s.colors} bounds=${s.bounds.map((v) => v.toFixed(1)).join(',')} centre=(${s.cx.toFixed(2)},${s.cy.toFixed(2)})`;
      if (f === 'dst') extra += ` bad=${d.meta.badRecords} hdr ST=${d.meta.st.trim()} CO=${d.meta.co.trim()} +X=${d.meta.px.trim()} -X=${d.meta.mx.trim()} +Y=${d.meta.py.trim()} -Y=${d.meta.my.trim()} LA="${d.meta.label.trim()}"`;
      if (f === 'jef') extra += ` hoop=${d.meta.hoop} ext=${d.meta.extents} colors=${d.meta.colors} pal=${d.meta.palette.join('/')} declLen=${d.meta.declaredLen} records=${d.meta.records}`;
    }
    console.log(`${f}: ${JSON.stringify(back)}${extra}`);
    report.push({ name, f, back });
  }
  // convert every format to every other and compare with the direct export
  for (const a of FORMATS) for (const b of FORMATS) {
    if (a === b) continue;
    const fa = path.join(OUT, `${name}.${a}`);
    if (!fs.existsSync(fa)) continue;
    const fb = path.join(OUT, `${name}.${a}2${b}.${b}`);
    const r = run(['--quiet', 'convert', fa, fb]);
    if (!r.ok) { console.log(`convert ${a}->${b} FAILED`, r.out.trim()); continue; }
    const x = info(fa), y = info(fb);
    const diffs = [];
    for (const k of ['st', 'cc', 'threads', 'w', 'h']) if (Math.abs((x[k] || 0) - (y[k] || 0)) > (k === 'w' || k === 'h' ? 0.2 : k === 'st' ? Math.max(2, x.st * 0.002) : 0)) diffs.push(`${k} ${x[k]}->${y[k]}`);
    if (x.trims !== y.trims) diffs.push(`trims ${x.trims}->${y.trims}`);
    if (diffs.length) console.log(`convert ${a}->${b}: ${diffs.join('; ')}`);
  }
}
fs.writeFileSync(path.join(OUT, 'report.json'), JSON.stringify(report, null, 1));
