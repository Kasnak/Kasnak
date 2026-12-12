// Kasnak QA (AGPL-3.0-or-later): sweep concave shapes x stitch types x angles and report needle
// drops outside the shape (tolerance = pull compensation + 0.25 mm). Designs go to
// target-qa/out/sweep/; failing ones are reported with their parameters.
//   node tests/qa/sweep_outside.js
'use strict';
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { execFileSync } = require('child_process');
const io = require('./lib/stitchio');

const ROOT = path.resolve(__dirname, '..', '..');
const K = process.env.KASNAK || path.join(ROOT, 'target-qa', 'release', 'kasnak.exe');
const OUT = path.join(ROOT, 'target-qa', 'out', 'sweep');
fs.mkdirSync(OUT, { recursive: true });

const P = (x, y) => ({ x: +x.toFixed(4), y: +y.toFixed(4) });
const circle = (cx, cy, r, n = 96, ccw = false) => Array.from({ length: n }, (_, i) => { const t = ((ccw ? -1 : 1) * 2 * Math.PI * i) / n; return P(cx + r * Math.cos(t), cy + r * Math.sin(t)); });
const star = (R, r, n = 5) => Array.from({ length: 2 * n }, (_, i) => { const t = -Math.PI / 2 + (Math.PI * i) / n; const rr = i % 2 ? r : R; return P(rr * Math.cos(t), rr * Math.sin(t)); });
const shapes = {
  L: [[P(-20, -20), P(-10, -20), P(-10, 10), P(20, 10), P(20, 20), P(-20, 20)]],
  C: [[...Array.from({ length: 49 }, (_, i) => { const t = Math.PI * (0.25 + 1.5 * i / 48); return P(25 * Math.cos(t), 25 * Math.sin(t)); }),
    ...Array.from({ length: 49 }, (_, i) => { const t = Math.PI * (0.25 + 1.5 * (48 - i) / 48); return P(15 * Math.cos(t), 15 * Math.sin(t)); })]],
  U: [[P(-20, -20), P(-12, -20), P(-12, 12), P(12, 12), P(12, -20), P(20, -20), P(20, 20), P(-20, 20)]],
  star: [star(25, 10)],
  comb: [[P(-40, -20), P(40, -20), P(40, 20), P(32, 20), P(32, -10), P(24, -10), P(24, 20), P(16, 20), P(16, -10), P(8, -10), P(8, 20),
    P(0, 20), P(0, -10), P(-8, -10), P(-8, 20), P(-16, 20), P(-16, -10), P(-24, -10), P(-24, 20), P(-32, 20), P(-32, -10), P(-40, -10)]],
  zigzag: [[P(-30, 0), P(-20, -15), P(-10, 0), P(0, -15), P(10, 0), P(20, -15), P(30, 0), P(30, 6), P(20, -9), P(10, 6), P(0, -9), P(-10, 6), P(-20, -9), P(-30, 6)]],
  ringhole: [circle(0, 0, 25), circle(5, 0, 12, 64, true)],
  frame: [[P(-25, -25), P(25, -25), P(25, 25), P(-25, 25)], [P(-21, -21), P(-21, 21), P(21, 21), P(21, -21)]],
  spiralarm: [[...Array.from({ length: 80 }, (_, i) => { const t = (i / 79) * 3 * Math.PI; return P((10 + 3 * t) * Math.cos(t), (10 + 3 * t) * Math.sin(t)); }),
    ...Array.from({ length: 80 }, (_, i) => { const t = ((79 - i) / 79) * 3 * Math.PI; return P((6 + 3 * t) * Math.cos(t), (6 + 3 * t) * Math.sin(t)); })]],
};
const kinds = {
  fill: (a) => ({ type: 'fill', angle_deg: a }),
  contour: () => ({ type: 'contour' }),
  contour_conc: () => ({ type: 'contour', spiral: false }),
  satin_auto: () => ({ type: 'satin' }),
  applique: () => ({ type: 'applique' }),
};
const results = [];
for (const [sn, rings] of Object.entries(shapes)) {
  for (const [kn, mk] of Object.entries(kinds)) {
    const angles = kn === 'fill' ? [0, 30, 45, 90, 135] : [0];
    for (const a of angles) {
      for (const fabric of ['woven-cotton', 'knit']) {
        if (fabric === 'knit' && kn !== 'fill') continue;
        const name = `${sn}_${kn}${kn === 'fill' ? a : ''}_${fabric}`;
        const d = { meta: { name }, settings: { machine: 'generic-jef', fabric }, palette: [{ color: '#c8102e', name: 'Red' }],
          objects: [{ id: crypto.randomUUID(), name, thread: 0, shape: { type: 'path', path: { subpaths: rings.map((r) => ({ nodes: r.map((p) => ({ p })), closed: true })) } }, stitch: mk(a), underlay: { mode: 'auto' } }] };
        const src = path.join(OUT, name + '.kas');
        fs.writeFileSync(src, JSON.stringify(d));
        const jef = path.join(OUT, name + '.jef');
        try { execFileSync(K, ['--quiet', 'stitch', src, '-o', jef], { timeout: 60000, stdio: 'pipe' }); }
        catch (e) { results.push({ name, error: String(e.stderr || e.message).slice(0, 200) }); continue; }
        const dec = io.decodeFile(jef);
        // tolerance: pull comp (0.2 + fabric add 0.2) + 0.25; applique cover is centred on the outline (cover_width/2)
        const tol = kn === 'applique' ? 1.5 + 0.35 : 0.2 + (fabric === 'knit' ? 0.2 : 0) + 0.3;
        const bad = io.outsidePoints(dec.cmds, rings, tol);
        const s = io.stats(dec.cmds);
        results.push({ name, stitches: s.stitches, trims: s.trims, outside: bad.length, worst: bad.sort((x, y) => y.d - x.d)[0] || null });
      }
    }
  }
}
for (const r of results) if (r.error || r.outside) console.log(JSON.stringify(r));
console.log('checked', results.length, 'designs;', results.filter((r) => r.outside).length, 'with outside points;', results.filter((r) => r.error).length, 'errors');
fs.writeFileSync(path.join(OUT, 'sweep.json'), JSON.stringify(results, null, 1));
