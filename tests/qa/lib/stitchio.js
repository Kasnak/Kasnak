// Kasnak QA helpers (AGPL-3.0-or-later): independent machine-file decoders and stitch analysis.
// Written from the public format descriptions in docs/formats/*.md; deliberately NOT sharing
// code with kasnak-formats so it can act as a second opinion.
//
// A decoded stream is an array of { x, y, k } in mm, Y down, absolute, with
// k in 'stitch' | 'jump' | 'trim' | 'color' | 'stop' | 'end'.
'use strict';
const fs = require('fs');

const i8 = (b) => (b > 127 ? b - 256 : b);

// ---------------------------------------------------------------- JEF
function decodeJef(buf) {
  const off = buf.readUInt32LE(0);
  const colors = buf.readUInt32LE(0x18);
  const out = [];
  const meta = {
    format: 'jef', colors, stitchOffset: off,
    declaredLen: buf.readUInt32LE(0x1c), hoop: buf.readUInt32LE(0x20),
    extents: [0, 1, 2, 3].map((i) => buf.readInt32LE(0x24 + 4 * i)),
    palette: [], records: 0, maxStitchDelta: 0,
  };
  for (let i = 0; i < colors; i++) meta.palette.push(buf.readUInt32LE(0x74 + 4 * i));
  let x = 0, y = 0, p = off;
  while (p + 1 < buf.length) {
    if (buf[p] === 0x80) {
      const c = buf[p + 1];
      if (c === 0x10) { out.push({ x, y, k: 'end' }); meta.records++; break; }
      const dx = i8(buf[p + 2]), dy = i8(buf[p + 3]);
      p += 4; meta.records += 2;
      if (c === 0x01) { out.push({ x, y, k: 'color' }); continue; }
      if (c === 0x02) {
        if (dx === 0 && dy === 0) { out.push({ x, y, k: 'trim' }); continue; }
        x += dx / 10; y -= dy / 10; out.push({ x, y, k: 'jump' }); continue;
      }
      out.push({ x, y, k: 'unknown' + c });
      continue;
    }
    const dx = i8(buf[p]), dy = i8(buf[p + 1]);
    p += 2; meta.records++;
    meta.maxStitchDelta = Math.max(meta.maxStitchDelta, Math.abs(dx), Math.abs(dy));
    x += dx / 10; y -= dy / 10; out.push({ x, y, k: 'stitch' });
  }
  return { cmds: round(out), meta };
}

// ---------------------------------------------------------------- DST
function dstDelta(b0, b1, b2) {
  let x = 0, y = 0;
  if (b0 & 0x01) x += 1; if (b0 & 0x02) x -= 1; if (b0 & 0x04) x += 9; if (b0 & 0x08) x -= 9;
  if (b0 & 0x80) y += 1; if (b0 & 0x40) y -= 1; if (b0 & 0x20) y += 9; if (b0 & 0x10) y -= 9;
  if (b1 & 0x01) x += 3; if (b1 & 0x02) x -= 3; if (b1 & 0x04) x += 27; if (b1 & 0x08) x -= 27;
  if (b1 & 0x80) y += 3; if (b1 & 0x40) y -= 3; if (b1 & 0x20) y += 27; if (b1 & 0x10) y -= 27;
  if (b2 & 0x04) x += 81; if (b2 & 0x08) x -= 81; if (b2 & 0x20) y += 81; if (b2 & 0x10) y -= 81;
  return [x, y];
}
function decodeDst(buf, { trimJumps = 3 } = {}) {
  const header = buf.slice(0, 512).toString('latin1');
  const field = (k) => { const m = header.match(new RegExp(k + ':([^\\r]*)')); return m ? m[1] : null; };
  const meta = { format: 'dst', label: field('LA'), st: field('ST'), co: field('CO'),
    px: field('\\+X'), mx: field('-X'), py: field('\\+Y'), my: field('-Y'), ax: field('AX'), ay: field('AY'),
    records: 0, badRecords: 0 };
  const raw = [];
  let x = 0, y = 0;
  for (let p = 512; p + 2 < buf.length; p += 3) {
    const b0 = buf[p], b1 = buf[p + 1], b2 = buf[p + 2];
    if (b2 === 0xf3 && b0 === 0 && b1 === 0) { raw.push({ x, y, k: 'end' }); break; }
    meta.records++;
    if ((b2 & 3) !== 3) meta.badRecords++;
    const [dx, dy] = dstDelta(b0, b1, b2);
    x += dx / 10; y -= dy / 10;
    const ctl = b2 & 0xc0;
    raw.push({ x, y, k: ctl === 0 ? 'stitch' : ctl === 0x80 ? 'jump' : ctl === 0xc0 ? 'color' : 'sequin' });
  }
  // runs of >= trimJumps jump records -> trim + jump (same rule as the docs)
  const out = [];
  for (let i = 0; i < raw.length;) {
    if (raw[i].k === 'jump') {
      let j = i; while (j < raw.length && raw[j].k === 'jump') j++;
      const start = i === 0 ? { x: 0, y: 0 } : raw[i - 1];
      if (j - i >= trimJumps) { out.push({ x: start.x, y: start.y, k: 'trim' }); out.push({ ...raw[j - 1], k: 'jump' }); }
      else for (let q = i; q < j; q++) out.push(raw[q]);
      i = j;
    } else { out.push(raw[i]); i++; }
  }
  return { cmds: round(out), raw: round(raw), meta };
}

// ---------------------------------------------------------------- EXP
function decodeExp(buf) {
  const out = [];
  let x = 0, y = 0;
  const meta = { format: 'exp', records: 0 };
  for (let p = 0; p + 1 < buf.length;) {
    if (buf[p] === 0x80) {
      const c = buf[p + 1];
      const dx = i8(buf[p + 2] || 0), dy = i8(buf[p + 3] || 0);
      p += 4; meta.records++;
      if (c === 0x01) { out.push({ x, y, k: 'color' }); continue; }
      if (c === 0x04 || c === 0x02) { x += dx / 10; y -= dy / 10; out.push({ x, y, k: c === 0x04 ? 'jump' : 'jump2' }); continue; }
      if (c === 0x80) { out.push({ x, y, k: 'trimcmd' }); continue; }
      out.push({ x, y, k: 'unknown' + c });
      continue;
    }
    const dx = i8(buf[p]), dy = i8(buf[p + 1]);
    p += 2; meta.records++;
    x += dx / 10; y -= dy / 10; out.push({ x, y, k: 'stitch' });
  }
  out.push({ x, y, k: 'end' });
  return { cmds: round(out), meta };
}

// ---------------------------------------------------------------- PES / PEC (from docs/formats/pes.md)
function decodePes(buf) {
  const magic = buf.slice(0, 8).toString('latin1');
  const pec = magic.startsWith('#PEC') ? 8 : buf.readUInt32LE(8);
  const meta = { format: 'pes', magic, pecOffset: pec, hoop: magic.startsWith('#PES') ? buf.readUInt16LE(12) : null };
  meta.label = buf.slice(pec + 3, pec + 19).toString('latin1');
  meta.nColors = buf[pec + 48] + 1;
  meta.palette = [...buf.slice(pec + 49, pec + 49 + meta.nColors)];
  const s2 = pec + 512;
  meta.graphicsOffset = buf[s2 + 2] | (buf[s2 + 3] << 8) | (buf[s2 + 4] << 16);
  meta.width = buf.readInt16LE(s2 + 8); meta.height = buf.readInt16LE(s2 + 10);
  let p = s2 + 20, x = 0, y = 0;
  const out = [];
  meta.longMax = 0; meta.shortMax = 0;
  const coord = () => {
    const b = buf[p];
    if (b & 0x80) {
      const flags = b & 0x70; let v = ((b & 0x0f) << 8) | buf[p + 1]; if (v & 0x800) v -= 0x1000; p += 2;
      meta.longMax = Math.max(meta.longMax, Math.abs(v));
      return { v, flags, long: true };
    }
    let v = b & 0x7f; if (v & 0x40) v -= 0x80; p += 1; meta.shortMax = Math.max(meta.shortMax, Math.abs(v));
    return { v, flags: 0, long: false };
  };
  while (p < buf.length) {
    if (buf[p] === 0xff) { out.push({ x, y, k: 'end' }); p++; break; }
    if (buf[p] === 0xfe && buf[p + 1] === 0xb0) { out.push({ x, y, k: 'color' }); p += 3; continue; }
    const cx = coord(), cy = coord();
    const flags = cx.flags | cy.flags;
    if (flags & 0x20) out.push({ x, y, k: 'trim' });
    x += cx.v / 10; y += cy.v / 10;
    if (flags & 0x30) { if (cx.v || cy.v) out.push({ x, y, k: 'jump' }); } else out.push({ x, y, k: 'stitch' });
  }
  meta.stitchEnd = p;
  meta.graphicsAt = s2 + meta.graphicsOffset;
  return { cmds: round(out), meta };
}

function round(cmds) {
  for (const c of cmds) { c.x = Math.round(c.x * 10) / 10; c.y = Math.round(c.y * 10) / 10; }
  return cmds;
}

function decodeFile(path) {
  const buf = fs.readFileSync(path);
  const ext = path.split('.').pop().toLowerCase();
  if (ext === 'jef') return decodeJef(buf);
  if (ext === 'dst') return decodeDst(buf);
  if (ext === 'exp') return decodeExp(buf);
  if (ext === 'pes' || ext === 'pec') return decodePes(buf);
  throw new Error('no QA decoder for ' + ext);
}

// ---------------------------------------------------------------- analysis
const dist = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);

// Segments that are actually sewn (consecutive needle drops).
function sewnSegments(cmds) {
  const segs = [];
  let prev = { x: 0, y: 0 }, penDown = false, color = 0;
  for (let i = 0; i < cmds.length; i++) {
    const c = cmds[i];
    if (c.k === 'stitch') {
      if (penDown) segs.push({ a: prev, b: c, i, color });
      penDown = true; prev = c;
    } else if (c.k === 'jump') { prev = c; penDown = true; /* a jump lands, next stitch sews from here */ }
    else if (c.k === 'trim') { penDown = true; }
    else if (c.k === 'color') { color++; }
  }
  return segs;
}

function stats(cmds) {
  const s = { stitches: 0, jumps: 0, trims: 0, colors: 0, stops: 0, ends: 0, short: 0, long: 0, maxLen: 0,
    minLen: Infinity, zero: 0, bounds: [Infinity, Infinity, -Infinity, -Infinity] };
  let prev = { x: 0, y: 0 };
  for (const c of cmds) {
    if (c.k === 'stitch') {
      s.stitches++;
      const l = dist(prev, c);
      if (l < 0.05) s.zero++;
      else { if (l < 0.3) s.short++; s.minLen = Math.min(s.minLen, l); }
      if (l > 7.05) s.long++;
      s.maxLen = Math.max(s.maxLen, l);
      s.bounds[0] = Math.min(s.bounds[0], c.x); s.bounds[1] = Math.min(s.bounds[1], c.y);
      s.bounds[2] = Math.max(s.bounds[2], c.x); s.bounds[3] = Math.max(s.bounds[3], c.y);
    } else if (c.k === 'jump') s.jumps++;
    else if (c.k === 'trim') s.trims++;
    else if (c.k === 'color') s.colors++;
    else if (c.k === 'stop') s.stops++;
    else if (c.k === 'end') s.ends++;
    prev = c;
  }
  s.width = s.bounds[2] - s.bounds[0];
  s.height = s.bounds[3] - s.bounds[1];
  s.cx = (s.bounds[0] + s.bounds[2]) / 2;
  s.cy = (s.bounds[1] + s.bounds[3]) / 2;
  return s;
}

// point-in-polygon (even-odd) over several rings
function inside(pt, rings) {
  let c = false;
  for (const r of rings) {
    for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
      const a = r[i], b = r[j];
      if ((a.y > pt.y) !== (b.y > pt.y) && pt.x < ((b.x - a.x) * (pt.y - a.y)) / (b.y - a.y) + a.x) c = !c;
    }
  }
  return c;
}
function segDist(p, a, b) {
  const dx = b.x - a.x, dy = b.y - a.y;
  const l2 = dx * dx + dy * dy;
  let t = l2 ? ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2 : 0;
  t = Math.max(0, Math.min(1, t));
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}
function distToRings(pt, rings) {
  let d = Infinity;
  for (const r of rings) for (let i = 0, j = r.length - 1; i < r.length; j = i++) d = Math.min(d, segDist(pt, r[j], r[i]));
  return d;
}
// Needle drops farther than `tol` outside the region.
function outsidePoints(cmds, rings, tol) {
  const bad = [];
  for (const c of cmds) {
    if (c.k !== 'stitch') continue;
    if (!inside(c, rings)) { const d = distToRings(c, rings); if (d > tol) bad.push({ x: c.x, y: c.y, d: +d.toFixed(2) }); }
  }
  return bad;
}

// Travel / non-row stitches that stay uncovered: for each sewn segment whose direction differs
// from the fill row angle (and its +90 underlay) by more than `tolDeg`, sample every 0.2 mm and
// count samples that no LATER sewn segment passes within `cover` mm. Returns uncovered pieces.
function visibleTravel(cmds, angleDeg, { tolDeg = 12, cover = 0.3, minLen = 0.8, color = null } = {}) {
  const segs = sewnSegments(cmds).filter((s) => color === null || s.color === color);
  const G = 0.5, grid = new Map();
  const key = (x, y) => Math.floor(x / G) + ',' + Math.floor(y / G);
  segs.forEach((s, idx) => {
    const n = Math.max(1, Math.ceil(dist(s.a, s.b) / (G / 2)));
    const seen = new Set();
    for (let i = 0; i <= n; i++) {
      const x = s.a.x + ((s.b.x - s.a.x) * i) / n, y = s.a.y + ((s.b.y - s.a.y) * i) / n;
      for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
        const k = (Math.floor(x / G) + dx) + ',' + (Math.floor(y / G) + dy);
        if (seen.has(k)) continue; seen.add(k);
        if (!grid.has(k)) grid.set(k, []); grid.get(k).push(idx);
      }
    }
  });
  const rowDir = (angleDeg * Math.PI) / 180;
  const angDiff = (a, b) => { let d = Math.abs(a - b) % Math.PI; return Math.min(d, Math.PI - d); };
  const out = [];
  let total = 0;
  segs.forEach((s, idx) => {
    const L = dist(s.a, s.b);
    if (L < minLen) return;
    const dir = Math.atan2(s.b.y - s.a.y, s.b.x - s.a.x);
    const tol = (tolDeg * Math.PI) / 180;
    if (angDiff(dir, rowDir) < tol || angDiff(dir, rowDir + Math.PI / 2) < tol) return;
    const n = Math.max(1, Math.round(L / 0.2));
    let unc = 0;
    for (let i = 1; i < n; i++) {
      const p = { x: s.a.x + ((s.b.x - s.a.x) * i) / n, y: s.a.y + ((s.b.y - s.a.y) * i) / n };
      const cand = grid.get(key(p.x, p.y)) || [];
      if (!cand.some((j) => j > idx && segDist(p, segs[j].a, segs[j].b) <= cover)) unc++;
    }
    const frac = unc / Math.max(1, n - 1);
    if (frac > 0.5) { out.push({ i: s.i, from: s.a, to: s.b, len: +L.toFixed(2), uncovered: +frac.toFixed(2) }); total += L * frac; }
  });
  return { pieces: out, totalMm: +total.toFixed(1) };
}

// Densest needle pile-up: max number of needle drops within `r` mm of any needle drop.
function pileUp(cmds, r = 0.3) {
  const pts = cmds.filter((c) => c.k === 'stitch');
  const G = r, grid = new Map();
  pts.forEach((p, i) => { const k = Math.floor(p.x / G) + ',' + Math.floor(p.y / G); if (!grid.has(k)) grid.set(k, []); grid.get(k).push(i); });
  let best = { n: 0 };
  pts.forEach((p) => {
    let n = 0;
    const gx = Math.floor(p.x / G), gy = Math.floor(p.y / G);
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) for (const j of grid.get((gx + dx) + ',' + (gy + dy)) || []) if (dist(p, pts[j]) <= r) n++;
    if (n > best.n) best = { n, x: p.x, y: p.y };
  });
  return best;
}

module.exports = { decodePes, pileUp, visibleTravel, decodeJef, decodeDst, decodeExp, decodeFile, stats, sewnSegments, inside, distToRings, outsidePoints, segDist, dist };
