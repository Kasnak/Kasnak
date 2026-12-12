// Kasnak QA (AGPL-3.0-or-later): tiny dependency-free rasteriser for decoded stitch streams.
// Draws stitches in sewing order (later on top) so travel sewn over earlier stitches stays visible,
// colouring by sequence (hue) or by colour block. Writes PNG with node's zlib.
'use strict';
const zlib = require('zlib');
const fs = require('fs');

function crc32(buf) {
  let c, crc = 0xffffffff;
  for (let n = 0; n < buf.length; n++) {
    c = (crc ^ buf[n]) & 0xff;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    crc = (crc >>> 8) ^ c;
  }
  return (crc ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}
function encodePng(w, h, rgb) {
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) { raw[y * (w * 3 + 1)] = 0; rgb.copy(raw, y * (w * 3 + 1) + 1, y * w * 3, (y + 1) * w * 3); }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
function hsv(h, s, v) {
  const i = Math.floor(h * 6), f = h * 6 - i, p = v * (1 - s), q = v * (1 - f * s), t = v * (1 - (1 - f) * s);
  const m = [[v, t, p], [q, v, p], [p, v, t], [p, q, v], [t, p, v], [v, p, q]][((i % 6) + 6) % 6];
  return m.map((x) => Math.round(x * 255));
}
const BLOCK = [[200, 16, 46], [0, 71, 171], [30, 30, 30], [230, 180, 0], [0, 155, 72], [140, 60, 200], [0, 170, 170]];

// cmds: decoded stream; view: {x0,y0,x1,y1} mm; opts: {ppm, mode:'seq'|'block', range:[i0,i1], width}
function render(cmds, view, file, opts = {}) {
  const ppm = opts.ppm || 30;
  const W = Math.round((view.x1 - view.x0) * ppm), H = Math.round((view.y1 - view.y0) * ppm);
  const img = Buffer.alloc(W * H * 3, 255);
  const thick = Math.max(1, (opts.width || 0.25) * ppm / 2);
  const put = (x, y, c) => { if (x >= 0 && y >= 0 && x < W && y < H) { const o = (y * W + x) * 3; img[o] = c[0]; img[o + 1] = c[1]; img[o + 2] = c[2]; } };
  const disc = (cx, cy, r, c) => { for (let y = Math.floor(cy - r); y <= cy + r; y++) for (let x = Math.floor(cx - r); x <= cx + r; x++) if ((x - cx) ** 2 + (y - cy) ** 2 <= r * r) put(x, y, c); };
  const line = (a, b, c, r, dash) => {
    const ax = (a.x - view.x0) * ppm, ay = (a.y - view.y0) * ppm, bx = (b.x - view.x0) * ppm, by = (b.y - view.y0) * ppm;
    const n = Math.max(1, Math.ceil(Math.hypot(bx - ax, by - ay) / Math.max(0.5, r / 2)));
    for (let i = 0; i <= n; i++) {
      if (dash && Math.floor((i / n) * Math.hypot(bx - ax, by - ay) / 6) % 2) continue;
      disc(ax + ((bx - ax) * i) / n, ay + ((by - ay) * i) / n, r, c);
    }
  };
  const total = cmds.length;
  const [i0, i1] = opts.range || [0, total];
  let prev = { x: 0, y: 0 }, block = 0;
  const marks = [];
  for (let i = 0; i < total; i++) {
    const c = cmds[i];
    if (c.k === 'color') block++;
    if (i >= i0 && i < i1) {
      if (c.k === 'stitch') {
        const col = opts.mode === 'block' ? BLOCK[block % BLOCK.length] : hsv((0.66 * (1 - (i - i0) / Math.max(1, i1 - i0))), 0.9, 0.85);
        line(prev, c, col, thick);
        disc((c.x - view.x0) * ppm, (c.y - view.y0) * ppm, thick * 1.2, [0, 0, 0]);
      } else if (c.k === 'jump') line(prev, c, [150, 150, 150], 1, true);
      else if (c.k === 'trim') marks.push(c);
    }
    prev = c;
  }
  for (const m of marks) { const x = (m.x - view.x0) * ppm, y = (m.y - view.y0) * ppm; for (let d = -6; d <= 6; d++) { put(Math.round(x + d), Math.round(y + d), [0, 0, 0]); put(Math.round(x + d), Math.round(y - d), [0, 0, 0]); } }
  fs.writeFileSync(file, encodePng(W, H, img));
  return { W, H };
}
module.exports = { render, encodePng };
