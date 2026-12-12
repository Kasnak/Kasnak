// Kasnak QA (AGPL-3.0-or-later): coverage check for auto-digitized designs. Maps the source image's
// foreground (pixels differing from the border/background colour, or opaque for transparent PNGs)
// onto the stitched design and reports foreground area that no stitch covers (gaps where fabric
// would show) and stitched area outside the foreground.
//   node tests/qa/coverage.js <image> <design.jef> [width_mm=80]
'use strict';
const fs = require('fs');
const { execFileSync } = require('child_process');
const io = require('./lib/stitchio');

const [imgPath, jefPath, widthArg] = process.argv.slice(2);
const widthMm = +(widthArg || 80);
const probe = execFileSync('ffprobe', ['-v', 'error', '-show_entries', 'stream=width,height', '-of', 'csv=p=0', imgPath], { encoding: 'utf8' }).trim().split(',').map(Number);
const [W, H] = probe;
const raw = execFileSync('ffmpeg', ['-v', 'error', '-i', imgPath, '-f', 'rawvideo', '-pix_fmt', 'rgba', '-'], { maxBuffer: 1 << 28 });
const px = (x, y) => raw.subarray((y * W + x) * 4, (y * W + x) * 4 + 4);
// background: transparent, or the most common border colour
const counts = new Map();
for (let x = 0; x < W; x++) for (const y of [0, H - 1]) { const p = px(x, y); const k = p[3] < 128 ? 'T' : `${p[0] >> 3},${p[1] >> 3},${p[2] >> 3}`; counts.set(k, (counts.get(k) || 0) + 1); }
const bgKey = [...counts.entries()].sort((a, b) => b[1] - a[1])[0][0];
const bg = bgKey === 'T' ? null : px(...(() => { for (let x = 0; x < W; x++) { const p = px(x, 0); if (`${p[0] >> 3},${p[1] >> 3},${p[2] >> 3}` === bgKey) return [x, 0]; } return [0, 0]; })());
const isFg = (x, y) => { const p = px(x, y); if (p[3] < 128) return false; if (!bg) return true; return Math.abs(p[0] - bg[0]) + Math.abs(p[1] - bg[1]) + Math.abs(p[2] - bg[2]) > 60; };
let x0 = W, y0 = H, x1 = -1, y1 = -1;
for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) if (isFg(x, y)) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y); }
const s = widthMm / (x1 - x0 + 1); // mm per px
const cx = (x0 + x1 + 1) / 2, cy = (y0 + y1 + 1) / 2;

// coverage grid at 0.1 mm from sewn segments (thread radius 0.25 mm)
const R = 0.1, ext = widthMm * 0.75;
const G = Math.ceil((2 * ext) / R);
const cov = new Uint8Array(G * G);
const mark = (x, y, r) => { const gx0 = Math.floor((x - r + ext) / R), gx1 = Math.ceil((x + r + ext) / R), gy0 = Math.floor((y - r + ext) / R), gy1 = Math.ceil((y + r + ext) / R); for (let gy = Math.max(0, gy0); gy <= Math.min(G - 1, gy1); gy++) for (let gx = Math.max(0, gx0); gx <= Math.min(G - 1, gx1); gx++) { const dx = gx * R - ext - x, dy = gy * R - ext - y; if (dx * dx + dy * dy <= r * r) cov[gy * G + gx] = 1; } };
const dec = io.decodeFile(jefPath);
for (const sg of io.sewnSegments(dec.cmds)) { const L = io.dist(sg.a, sg.b); const n = Math.max(1, Math.ceil(L / 0.05)); for (let i = 0; i <= n; i++) mark(sg.a.x + ((sg.b.x - sg.a.x) * i) / n, sg.a.y + ((sg.b.y - sg.a.y) * i) / n, 0.25); }
const covered = (xm, ym) => { const gx = Math.round((xm + ext) / R), gy = Math.round((ym + ext) / R); return gx >= 0 && gy >= 0 && gx < G && gy < G && cov[gy * G + gx] === 1; };

// uncovered foreground pixels, ignoring a 1-px rim of the foreground (anti-aliasing)
let fg = 0, gap = 0; const gaps = [];
for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) {
  if (!isFg(x, y)) continue;
  if (!(isFg(x - 1, y) && isFg(x + 1, y) && isFg(x, y - 1) && isFg(x, y + 1))) continue;
  fg++;
  const xm = (x + 0.5 - cx) * s, ym = (y + 0.5 - cy) * s;
  if (!covered(xm, ym)) { gap++; gaps.push([x, y, xm, ym]); }
}
// cluster gaps (4-connected in pixel space)
const key = (x, y) => x + ',' + y; const set = new Set(gaps.map(([x, y]) => key(x, y))); const seen = new Set(); const clusters = [];
for (const [x, y, xm, ym] of gaps) { const k = key(x, y); if (seen.has(k)) continue; const st = [[x, y]]; seen.add(k); let n = 0, sx = 0, sy = 0; while (st.length) { const [a, b] = st.pop(); n++; sx += a; sy += b; for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) { const kk = key(a + dx, b + dy); if (set.has(kk) && !seen.has(kk)) { seen.add(kk); st.push([a + dx, b + dy]); } } } clusters.push({ areaMm2: +(n * s * s).toFixed(2), at: [+((sx / n + 0.5 - cx) * s).toFixed(1), +((sy / n + 0.5 - cy) * s).toFixed(1)] }); }
clusters.sort((a, b) => b.areaMm2 - a.areaMm2);
console.log(JSON.stringify({ image: imgPath, mmPerPx: +s.toFixed(4), foregroundMm2: +(fg * s * s).toFixed(1), uncoveredMm2: +(gap * s * s).toFixed(2), uncoveredPct: +((100 * gap) / Math.max(1, fg)).toFixed(2), biggestGaps: clusters.slice(0, 5) }));
