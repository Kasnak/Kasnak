// Kasnak QA (AGPL-3.0-or-later): area coverage of single-object area designs (fill / contour / auto
// satin) from tests/qa/designs: samples the shape (inset 0.3 mm) every 0.1 mm and reports area that
// no sewn segment covers within 0.25 mm (thread half-width), i.e. where fabric would show.
//   node tests/qa/shape_coverage.js [regex]     (needs run_designs.js outputs)
'use strict';
const fs = require('fs');
const path = require('path');
const io = require('./lib/stitchio');
const ROOT = path.resolve(__dirname, '..', '..');
const OUT = path.join(ROOT, 'target-qa', 'out', 'designs');
const filter = process.argv[2] ? new RegExp(process.argv[2]) : /^(fill|contour|auto|loop|satin_line|column)/;
for (const f of fs.readdirSync(path.join(__dirname, 'designs')).filter((f) => f.endsWith('.kas')).sort()) {
  const name = f.replace(/\.kas$/, '');
  if (!filter.test(name)) continue;
  const d = JSON.parse(fs.readFileSync(path.join(__dirname, 'designs', f), 'utf8'));
  if (d.objects.length !== 1) continue;
  const o = d.objects[0];
  if (o.shape.type !== 'path' || o.shape.path.subpaths.some((s) => s.nodes.some((n) => n.h_in || n.h_out))) continue;
  const jef = path.join(OUT, name + '.jef');
  if (!fs.existsSync(jef)) continue;
  let rings = o.shape.path.subpaths.map((s) => s.nodes.map((n) => n.p));
  let insideFn;
  if (o.stitch.type === 'satin' && (o.stitch.centre_line || !o.shape.path.subpaths[0].closed)) {
    // centre-line satin: the band of `width` around the path
    const pts = rings[0], closed = o.shape.path.subpaths[0].closed, hw = o.stitch.width / 2 - 0.3;
    insideFn = (p) => { let m = Infinity; for (let i = 0; i + (closed ? 0 : 1) < pts.length; i++) m = Math.min(m, io.segDist(p, pts[i], pts[(i + 1) % pts.length])); return m <= hw; };
  } else insideFn = (p) => io.inside(p, rings) && io.distToRings(p, rings) >= 0.3;
  const segs = io.sewnSegments(io.decodeFile(jef).cmds);
  const G = 0.5, grid = new Map();
  segs.forEach((s, k) => { const n = Math.ceil(io.dist(s.a, s.b) / 0.25) + 1; const seen = new Set(); for (let i = 0; i <= n; i++) { const x = s.a.x + ((s.b.x - s.a.x) * i) / n, y = s.a.y + ((s.b.y - s.a.y) * i) / n; const key = Math.floor(x / G) + ',' + Math.floor(y / G); if (!seen.has(key)) { seen.add(key); if (!grid.has(key)) grid.set(key, []); grid.get(key).push(k); } } });
  const xs = rings.flat().map((p) => p.x), ys = rings.flat().map((p) => p.y);
  let tot = 0, unc = 0; const holes = [];
  const step = 0.1;
  for (let y = Math.min(...ys); y <= Math.max(...ys); y += step) for (let x = Math.min(...xs); x <= Math.max(...xs); x += step) {
    const p = { x, y };
    if (!insideFn(p)) continue;
    tot++;
    let ok = false;
    for (let dx = -1; dx <= 1 && !ok; dx++) for (let dy = -1; dy <= 1 && !ok; dy++) for (const k of grid.get((Math.floor(x / G) + dx) + ',' + (Math.floor(y / G) + dy)) || []) if (io.segDist(p, segs[k].a, segs[k].b) <= 0.25) { ok = true; break; }
    if (!ok) { unc++; if (holes.length < 4 && !holes.some((h) => Math.hypot(h[0] - x, h[1] - y) < 2)) holes.push([+x.toFixed(1), +y.toFixed(1)]); }
  }
  console.log(`${name.padEnd(28)} ${o.stitch.type.padEnd(8)} area ${(tot * step * step).toFixed(0).padStart(6)} mm2  uncovered ${(unc * step * step).toFixed(2).padStart(6)} mm2 (${((100 * unc) / Math.max(1, tot)).toFixed(2)}%)  e.g. ${JSON.stringify(holes)}`);
}
