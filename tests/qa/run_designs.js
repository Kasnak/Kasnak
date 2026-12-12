// Kasnak QA (AGPL-3.0-or-later): stitches every design in tests/qa/designs, exports JEF (decoded by
// tests/qa/lib/stitchio.js), renders PNG previews and runs objective checks.
//
//   node tests/qa/run_designs.js [filter]        (outputs: target-qa/out/designs/)
// Env: KASNAK (path to kasnak.exe), QA_OUT, QA_PNG=0 to skip previews.
'use strict';
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');
const io = require('./lib/stitchio');

const ROOT = path.resolve(__dirname, '..', '..');
const K = process.env.KASNAK || path.join(ROOT, 'target-qa', 'release', 'kasnak.exe');
const OUT = process.env.QA_OUT || path.join(ROOT, 'target-qa', 'out', 'designs');
fs.mkdirSync(OUT, { recursive: true });
const filter = process.argv[2] ? new RegExp(process.argv[2]) : null;

function kas(args, timeout = 120000) {
  const t0 = Date.now();
  try {
    const out = execFileSync(K, args, { encoding: 'utf8', timeout, stdio: ['ignore', 'pipe', 'pipe'] });
    return { ok: true, out, ms: Date.now() - t0 };
  } catch (e) {
    return { ok: false, out: (e.stdout || '') + (e.stderr || ''), code: e.status, signal: e.signal, ms: Date.now() - t0 };
  }
}

// Flatten design shapes (corner-only polygons) to rings per object.
function ringsOf(o) {
  if (o.shape.type !== 'path') return null;
  const subs = o.shape.path.subpaths;
  if (subs.some((s) => s.nodes.some((n) => n.h_in || n.h_out))) return null;
  return subs.map((s) => s.nodes.map((n) => n.p));
}

const rows = [];
for (const f of fs.readdirSync(path.join(__dirname, 'designs')).filter((f) => f.endsWith('.kas')).sort()) {
  const name = f.replace(/\.kas$/, '');
  if (filter && !filter.test(name)) continue;
  const src = path.join(__dirname, 'designs', f);
  const d = JSON.parse(fs.readFileSync(src, 'utf8'));
  const info = kas(['info', src, '--json']);
  let j = null;
  try { j = JSON.parse(info.out); } catch { /* */ }
  const jef = path.join(OUT, name + '.jef');
  const st = kas(['--quiet', 'stitch', src, '-o', jef]);
  const row = { name, ok: info.ok && st.ok, ms: st.ms };
  if (j) Object.assign(row, { stitches: j.stats.stitch_count, trims: j.stats.trim_count, jumps: j.stats.jump_count, colors: j.stats.thread_count, w: +j.stats.width_mm.toFixed(1), h: +j.stats.height_mm.toFixed(1), warnings: j.warnings.map((w) => w.code).join(',') });
  if (st.ok && fs.existsSync(jef)) {
    const dec = io.decodeFile(jef);
    const s = io.stats(dec.cmds);
    row.dec = { short: s.short, zero: s.zero, long: s.long, maxLen: +s.maxLen.toFixed(2), cx: +s.cx.toFixed(1), cy: +s.cy.toFixed(1) };
    // single-object designs: needle drops outside the shape
    if (d.objects.length === 1) {
      const rings = ringsOf(d.objects[0]);
      const k = d.objects[0].stitch.type;
      if (rings && ['fill', 'contour'].includes(k) && rings.every((r) => r.length > 2) && d.objects[0].shape.path.subpaths.every((s) => s.closed)) {
        const bad = io.outsidePoints(dec.cmds, rings, 0.45);
        row.outside = bad.length;
        if (bad.length) row.outsideWorst = bad.sort((a, b) => b.d - a.d).slice(0, 3);
      }
    }
    // jump / trim positions
    row.trimAt = dec.cmds.filter((c) => c.k === 'trim').map((c) => `${c.x},${c.y}`).slice(0, 6).join(' ');
  } else row.err = (st.out || info.out).trim().slice(0, 300);
  if (process.env.QA_PNG !== '0' && st.ok) {
    kas(['--quiet', 'preview', src, '-o', path.join(OUT, name + '.png'), '--size', '2400', '--flat', '--jumps']);
  }
  rows.push(row);
  console.log(JSON.stringify(row));
}
fs.writeFileSync(path.join(OUT, 'summary.json'), JSON.stringify(rows, null, 1));
