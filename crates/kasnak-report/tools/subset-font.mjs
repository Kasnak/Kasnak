// Reduce a TrueType font to the characters Kasnak reports print (Latin, Latin-1, Latin
// Extended-A incl. Turkish, common punctuation and symbols). Run with node:
//
//   node crates/kasnak-report/tools/subset-font.mjs <input.ttf> <output.ttf>
//
// Kept tables: head, hhea, maxp, OS/2, hmtx, cmap (rebuilt, format 4), loca + glyf (rebuilt,
// glyphs renumbered, hinting instructions removed), name (copyright and licence), post
// (version 3, no glyph names). Layout tables (GSUB, GPOS, GDEF) and hinting tables are dropped:
// the report writer measures advance widths only. The result keeps its cmap, so the crate can
// look glyphs up at run time; `subsetter` then subsets it again per PDF.
//
// Licence of this script: AGPL-3.0-or-later (part of Kasnak). The fonts it processes keep their
// own licence (SIL OFL 1.1 for the bundled Noto Sans).

import { readFileSync, writeFileSync } from 'node:fs';

const [input, output] = process.argv.slice(2);
if (!input || !output) {
  console.error('usage: node subset-font.mjs <input.ttf> <output.ttf>');
  process.exit(2);
}

/** Code points to keep (inclusive ranges). */
const RANGES = [
  [0x20, 0x7e],
  [0xa0, 0xff],
  [0x100, 0x17f],
  [0x218, 0x21b],
  [0x2c6, 0x2c7],
  [0x2d8, 0x2dd],
  [0x2013, 0x2014],
  [0x2018, 0x201e],
  [0x2020, 0x2022],
  [0x2026, 0x2026],
  [0x2030, 0x2030],
  [0x2032, 0x2033],
  [0x2039, 0x203a],
  [0x2044, 0x2044],
  [0x20ac, 0x20ac],
  [0x20ba, 0x20ba],
  [0x2116, 0x2116],
  [0x2122, 0x2122],
  [0x2190, 0x2193],
  [0x2212, 0x2212],
  [0x2215, 0x2215],
  [0x2248, 0x2248],
  [0x2260, 0x2260],
  [0x2264, 0x2265],
  [0x2300, 0x2300],
  [0x25a0, 0x25a1],
  [0x25cf, 0x25cf],
  [0x2713, 0x2713],
];

const src = readFileSync(input);
const u16 = (o) => src.readUInt16BE(o);
const i16 = (o) => src.readInt16BE(o);
const u32 = (o) => src.readUInt32BE(o);

const tables = {};
for (let i = 0; i < u16(4); i++) {
  const r = 12 + i * 16;
  tables[src.toString('latin1', r, r + 4)] = { off: u32(r + 8), len: u32(r + 12) };
}
const table = (tag) => {
  const t = tables[tag];
  if (!t) throw new Error(`missing table ${tag}`);
  return src.subarray(t.off, t.off + t.len);
};

const head = Buffer.from(table('head'));
const maxp = Buffer.from(table('maxp'));
const hhea = Buffer.from(table('hhea'));
const numGlyphs = maxp.readUInt16BE(4);
const longLoca = head.readInt16BE(50) === 1;
const loca = table('loca');
const glyf = table('glyf');
const glyphRange = (g) =>
  longLoca
    ? [loca.readUInt32BE(g * 4), loca.readUInt32BE(g * 4 + 4)]
    : [loca.readUInt16BE(g * 2) * 2, loca.readUInt16BE(g * 2 + 2) * 2];

// ----- cmap: find the Unicode BMP subtable (format 4) -------------------------------------
const cmapOff = tables.cmap.off;
let sub = -1;
for (let i = 0; i < u16(cmapOff + 2); i++) {
  const r = cmapOff + 4 + i * 8;
  const pid = u16(r);
  const eid = u16(r + 2);
  if ((pid === 3 && eid === 1) || (pid === 0 && eid === 3)) {
    const o = cmapOff + u32(r + 4);
    if (u16(o) === 4) sub = o;
  }
}
if (sub < 0) throw new Error('no format 4 Unicode cmap');
const segCount = u16(sub + 6) / 2;
const endsAt = sub + 14;
const startsAt = endsAt + segCount * 2 + 2;
const deltasAt = startsAt + segCount * 2;
const rangesAt = deltasAt + segCount * 2;
function glyphOf(cp) {
  for (let i = 0; i < segCount; i++) {
    const end = u16(endsAt + i * 2);
    const start = u16(startsAt + i * 2);
    if (cp < start || cp > end) continue;
    const delta = u16(deltasAt + i * 2);
    const ro = u16(rangesAt + i * 2);
    if (ro === 0) return (cp + delta) & 0xffff;
    const at = rangesAt + i * 2 + ro + (cp - start) * 2;
    const g = u16(at);
    return g === 0 ? 0 : (g + delta) & 0xffff;
  }
  return 0;
}

// ----- glyph closure ----------------------------------------------------------------------
const charMap = new Map(); // code point -> old glyph id
for (const [a, b] of RANGES) {
  for (let cp = a; cp <= b; cp++) {
    const g = glyphOf(cp);
    if (g !== 0 && g < numGlyphs) charMap.set(cp, g);
  }
}
const keep = new Set([0]);
const stack = [...charMap.values()];
function components(g) {
  const [s, e] = glyphRange(g);
  if (e <= s) return [];
  if (glyf.readInt16BE(s) >= 0) return [];
  const out = [];
  let o = s + 10;
  for (;;) {
    const flags = glyf.readUInt16BE(o);
    out.push(glyf.readUInt16BE(o + 2));
    o += 4 + (flags & 0x0001 ? 4 : 2);
    if (flags & 0x0008) o += 2;
    else if (flags & 0x0040) o += 4;
    else if (flags & 0x0080) o += 8;
    if (!(flags & 0x0020)) break;
  }
  return out;
}
while (stack.length) {
  const g = stack.pop();
  if (keep.has(g)) continue;
  keep.add(g);
  stack.push(...components(g));
}
const order = [...keep].sort((a, b) => a - b);
const newId = new Map(order.map((g, i) => [g, i]));

// ----- glyf + loca (renumbered, no instructions) ------------------------------------------
function stripped(g) {
  const [s, e] = glyphRange(g);
  if (e <= s) return Buffer.alloc(0);
  const data = Buffer.from(glyf.subarray(s, e));
  const contours = data.readInt16BE(0);
  if (contours >= 0) {
    const ilAt = 10 + contours * 2;
    const il = data.readUInt16BE(ilAt);
    const out = Buffer.concat([data.subarray(0, ilAt), Buffer.alloc(2), data.subarray(ilAt + 2 + il)]);
    return out;
  }
  let o = 10;
  for (;;) {
    const flags = data.readUInt16BE(o);
    data.writeUInt16BE(flags & ~0x0100, o);
    data.writeUInt16BE(newId.get(data.readUInt16BE(o + 2)), o + 2);
    o += 4 + (flags & 0x0001 ? 4 : 2);
    if (flags & 0x0008) o += 2;
    else if (flags & 0x0040) o += 4;
    else if (flags & 0x0080) o += 8;
    if (!(flags & 0x0020)) break;
  }
  return data.subarray(0, o);
}
const glyphParts = [];
const newLoca = Buffer.alloc((order.length + 1) * 4);
let pos = 0;
order.forEach((g, i) => {
  newLoca.writeUInt32BE(pos, i * 4);
  let d = stripped(g);
  if (d.length % 4) d = Buffer.concat([d, Buffer.alloc(4 - (d.length % 4))]);
  glyphParts.push(d);
  pos += d.length;
});
newLoca.writeUInt32BE(pos, order.length * 4);
const newGlyf = Buffer.concat(glyphParts);

// ----- hmtx / hhea / maxp / head ----------------------------------------------------------
const hmtx = table('hmtx');
const numH = hhea.readUInt16BE(34);
const metric = (g) => {
  const adv = hmtx.readUInt16BE(Math.min(g, numH - 1) * 4);
  const lsb = g < numH ? hmtx.readInt16BE(g * 4 + 2) : hmtx.readInt16BE(numH * 4 + (g - numH) * 2);
  return [adv, lsb];
};
const newHmtx = Buffer.alloc(order.length * 4);
order.forEach((g, i) => {
  const [adv, lsb] = metric(g);
  newHmtx.writeUInt16BE(adv, i * 4);
  newHmtx.writeInt16BE(lsb, i * 4 + 2);
});
hhea.writeUInt16BE(order.length, 34);
maxp.writeUInt16BE(order.length, 4);
head.writeInt16BE(1, 50); // long loca
head.writeUInt32BE(0, 8); // checkSumAdjustment, set below

// ----- cmap (format 4, one segment per run of consecutive code points and glyph ids) ------
const pairs = [...charMap.entries()].map(([cp, g]) => [cp, newId.get(g)]).sort((a, b) => a[0] - b[0]);
const segs = [];
for (const [cp, g] of pairs) {
  const last = segs[segs.length - 1];
  if (last && cp === last.end + 1 && g - cp === last.delta) last.end = cp;
  else segs.push({ start: cp, end: cp, delta: g - cp });
}
segs.push({ start: 0xffff, end: 0xffff, delta: 1 });
const n = segs.length;
const f4 = Buffer.alloc(16 + n * 8);
let es = 0;
while (1 << (es + 1) <= n) es++;
f4.writeUInt16BE(4, 0);
f4.writeUInt16BE(f4.length, 2);
f4.writeUInt16BE(0, 4);
f4.writeUInt16BE(n * 2, 6);
f4.writeUInt16BE(2 * (1 << es), 8);
f4.writeUInt16BE(es, 10);
f4.writeUInt16BE(n * 2 - 2 * (1 << es), 12);
segs.forEach((s, i) => {
  f4.writeUInt16BE(s.end, 14 + i * 2);
  f4.writeUInt16BE(s.start, 16 + n * 2 + i * 2);
  f4.writeUInt16BE((s.delta + 0x10000) & 0xffff, 16 + n * 4 + i * 2);
  f4.writeUInt16BE(0, 16 + n * 6 + i * 2);
});
const cmap = Buffer.alloc(4 + 16);
cmap.writeUInt16BE(0, 0);
cmap.writeUInt16BE(2, 2);
cmap.writeUInt16BE(0, 4); // platform 0 (Unicode), encoding 3 (BMP)
cmap.writeUInt16BE(3, 6);
cmap.writeUInt32BE(20, 8);
cmap.writeUInt16BE(3, 12); // platform 3 (Windows), encoding 1 (Unicode BMP)
cmap.writeUInt16BE(1, 14);
cmap.writeUInt32BE(20, 16);
const newCmap = Buffer.concat([cmap, f4]);

// ----- post version 3 (no glyph names) ----------------------------------------------------
const post = Buffer.from(table('post').subarray(0, 32));
post.writeUInt32BE(0x00030000, 0);

// ----- write ------------------------------------------------------------------------------
const out = {
  'OS/2': Buffer.from(table('OS/2')),
  cmap: newCmap,
  glyf: newGlyf,
  head,
  hhea,
  hmtx: newHmtx,
  loca: newLoca,
  maxp,
  name: Buffer.from(table('name')),
  post,
};
const tags = Object.keys(out).sort();
const checksum = (buf) => {
  const padded = buf.length % 4 ? Buffer.concat([buf, Buffer.alloc(4 - (buf.length % 4))]) : buf;
  let sum = 0;
  for (let i = 0; i < padded.length; i += 4) sum = (sum + padded.readUInt32BE(i)) >>> 0;
  return sum;
};
let es2 = 0;
while (1 << (es2 + 1) <= tags.length) es2++;
const header = Buffer.alloc(12 + tags.length * 16);
header.writeUInt32BE(0x00010000, 0);
header.writeUInt16BE(tags.length, 4);
header.writeUInt16BE(16 * (1 << es2), 6);
header.writeUInt16BE(es2, 8);
header.writeUInt16BE(tags.length * 16 - 16 * (1 << es2), 10);
let offset = header.length;
const bodies = [];
tags.forEach((tag, i) => {
  const data = out[tag];
  const r = 12 + i * 16;
  header.write(tag, r, 'latin1');
  header.writeUInt32BE(checksum(data), r + 4);
  header.writeUInt32BE(offset, r + 8);
  header.writeUInt32BE(data.length, r + 12);
  const padded = data.length % 4 ? Buffer.concat([data, Buffer.alloc(4 - (data.length % 4))]) : data;
  bodies.push(padded);
  offset += padded.length;
});
const font = Buffer.concat([header, ...bodies]);
const headAt = 12 + tags.indexOf('head') * 16;
const headOffset = font.readUInt32BE(headAt + 8);
font.writeUInt32BE((0xb1b0afba - checksum(font)) >>> 0, headOffset + 8);
writeFileSync(output, font);
console.log(`${input}: ${numGlyphs} glyphs, ${src.length} bytes -> ${order.length} glyphs, ${charMap.size} characters, ${font.length} bytes`);
