// Kasnak QA (AGPL-3.0-or-later): generates the QA test designs as legacy (v0, bare JSON) .kas
// files under tests/qa/designs/. Every design is self-contained; shapes are polygons (corner
// nodes) unless the name says "bez" so the analyser can test needle points against them.
//
//   node tests/qa/gen_designs.js
'use strict';
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const OUT = path.join(__dirname, 'designs');
fs.mkdirSync(OUT, { recursive: true });

const P = (x, y) => ({ x: +x.toFixed(4), y: +y.toFixed(4) });
const sub = (pts, closed = true) => ({ nodes: pts.map((p) => ({ p, kind: 'corner' })), closed });
const circlePts = (cx, cy, r, n = 128, ccw = false) => {
  const a = [];
  for (let i = 0; i < n; i++) { const t = ((ccw ? -1 : 1) * 2 * Math.PI * i) / n; a.push(P(cx + r * Math.cos(t), cy + r * Math.sin(t))); }
  return a;
};
const rectPts = (x, y, w, h) => [P(x, y), P(x + w, y), P(x + w, y + h), P(x, y + h)];
const starPts = (cx, cy, R, r, n = 5) => {
  const a = [];
  for (let i = 0; i < 2 * n; i++) { const t = -Math.PI / 2 + (Math.PI * i) / n; const rr = i % 2 ? r : R; a.push(P(cx + rr * Math.cos(t), cy + rr * Math.sin(t))); }
  return a;
};
const bezEllipse = (cx, cy, rx, ry) => {
  const K = 0.5522847498;
  const n = (p, hi, ho) => ({ p, h_in: hi, h_out: ho, kind: 'symmetric' });
  return { closed: true, nodes: [
    n(P(cx + rx, cy), P(cx + rx, cy - ry * K), P(cx + rx, cy + ry * K)),
    n(P(cx, cy + ry), P(cx + rx * K, cy + ry), P(cx - rx * K, cy + ry)),
    n(P(cx - rx, cy), P(cx - rx, cy + ry * K), P(cx - rx, cy - ry * K)),
    n(P(cx, cy - ry), P(cx - rx * K, cy - ry), P(cx + rx * K, cy - ry)),
  ] };
};

const PAL = [
  { color: '#c8102e', name: 'Red' }, { color: '#0047ab', name: 'Blue' }, { color: '#1b1b1b', name: 'Black' },
  { color: '#ffcd00', name: 'Yellow' }, { color: '#009b48', name: 'Green' },
];
const fill = (o = {}) => ({ type: 'fill', angle_deg: 45, spacing: 0.4, stitch_length: 3.5, stagger: 4, pull_comp: 0.2, min_segment: 0.5, travel_inset: 0.4, ...o });
const satin = (o = {}) => ({ type: 'satin', spacing: 0.4, pull_comp: 0.2, pull_comp_percent: 0, short_stitches: true, split_width: 7, width: 3, centre_line: false, ...o });
const contour = (o = {}) => ({ type: 'contour', spacing: 0.4, stitch_length: 2.5, spiral: true, inward: true, ...o });
const run = (o = {}) => ({ type: 'run', length: 2.5, repeats: 1, ...o });
const applique = (o = {}) => ({ type: 'applique', tack_down_width: 1.5, cover_width: 3, cover_spacing: 0.4, stops: true, ...o });

function obj(name, shape, stitch, thread = 0, extra = {}) {
  return { id: crypto.randomUUID(), name, thread, shape, stitch, underlay: { mode: 'auto' }, visible: true, locked: false, ...extra };
}
const pathShape = (...subs) => ({ type: 'path', path: { subpaths: subs } });

function design(name, objects, settings = {}) {
  const d = { meta: { name, author: 'qa', notes: '' }, settings: { machine: 'generic-vp3', fabric: 'woven-cotton', travel_threshold: 2.0, ...settings }, palette: PAL, objects };
  fs.writeFileSync(path.join(OUT, name + '.kas'), JSON.stringify(d, null, 1));
  return d;
}

// ------------------------------------------------------------------ fills
design('fill_holes', [obj('rect with 2 holes', pathShape(sub(rectPts(-30, -20, 60, 40)), sub(circlePts(-12, 0, 8, 96, true)), sub(rectPts(8, -5, 12, 10).reverse())), fill())]);
design('fill_thin_bar_45', [obj('bar 100x3 @45', pathShape(sub(rectPts(-50, -1.5, 100, 3))), fill())]);
design('fill_thin_bar_0', [obj('bar 100x3 @0', pathShape(sub(rectPts(-50, -1.5, 100, 3))), fill({ angle_deg: 0 }))]);
design('fill_thin_bar_90', [obj('bar 100x3 @90', pathShape(sub(rectPts(-50, -1.5, 100, 3))), fill({ angle_deg: 90 }))]);
design('fill_sliver', [obj('sliver', pathShape(sub([P(-40, -1), P(40, 0), P(-40, 1)])), fill())]);
design('fill_tiny', [
  obj('1x1 square', pathShape(sub(rectPts(-10, -0.5, 1, 1))), fill()),
  obj('2mm circle', pathShape(sub(circlePts(0, 0, 1, 48))), fill(), 1),
  obj('3mm star', pathShape(sub(starPts(10, 0, 1.5, 0.6))), fill(), 2),
]);
design('fill_tiny_1x1', [obj('1x1 square', pathShape(sub(rectPts(-0.5, -0.5, 1, 1))), fill())]);
design('fill_tiny_2mm', [obj('2mm circle', pathShape(sub(circlePts(0, 0, 1, 48))), fill())]);
design('fill_circle150', [obj('150mm circle', pathShape(sub(circlePts(0, 0, 75, 256))), fill())]);
design('fill_square150_0', [obj('150 square @0', pathShape(sub(rectPts(-75, -75, 150, 150))), fill({ angle_deg: 0 }))]);
design('fill_comb', [obj('comb', pathShape(sub([
  P(-40, -20), P(40, -20), P(40, 20), P(32, 20), P(32, -10), P(24, -10), P(24, 20), P(16, 20), P(16, -10), P(8, -10), P(8, 20),
  P(0, 20), P(0, -10), P(-8, -10), P(-8, 20), P(-16, 20), P(-16, -10), P(-24, -10), P(-24, 20), P(-32, 20), P(-32, -10), P(-40, -10)].map((p) => p))), fill({ angle_deg: 0 }))]);
design('fill_comb_45', [obj('comb45', pathShape(sub([
  P(-40, -20), P(40, -20), P(40, 20), P(32, 20), P(32, -10), P(24, -10), P(24, 20), P(16, 20), P(16, -10), P(8, -10), P(8, 20),
  P(0, 20), P(0, -10), P(-8, -10), P(-8, 20), P(-16, 20), P(-16, -10), P(-24, -10), P(-24, 20), P(-32, 20), P(-32, -10), P(-40, -10)])), fill())]);
const holes9 = []; for (let i = -1; i <= 1; i++) for (let j = -1; j <= 1; j++) holes9.push(sub(circlePts(i * 22, j * 22, 6, 48, true)));
design('fill_9holes', [obj('disc 9 holes', pathShape(sub(circlePts(0, 0, 40, 160)), ...holes9), fill())]);
design('fill_bez_ellipse', [obj('bezier ellipse', pathShape(bezEllipse(0, 0, 30, 18)), fill({ angle_deg: 20 }))]);

// ------------------------------------------------------------------ satin lines (open)
const sCurve = [];
for (let i = 0; i <= 200; i++) { const t = i / 200; sCurve.push(P(-30 + 60 * t, 6 * Math.sin(t * 4 * Math.PI))); }
design('satin_s_curve_w3', [obj('S curve w3', pathShape(sub(sCurve, false)), satin({ width: 3 }))]);
const tight = []; // spiral-ish tight curve radius ~2.5 mm
for (let i = 0; i <= 120; i++) { const t = (i / 120) * 1.5 * Math.PI; tight.push(P(2.5 * Math.cos(t), 2.5 * Math.sin(t))); }
design('satin_tight_arc_r2.5_w3', [obj('tight arc', pathShape(sub([P(10, -10), P(2.5, -10), ...tight.map((p) => P(p.x, p.y - 7.5))], false)), satin({ width: 3 }))]);
design('satin_zigzag_corners_w3', [obj('corners 90/60/30', pathShape(sub([P(-40, 10), P(-25, -10), P(-10, 10), P(0, -10), P(5, 10), P(20, 10), P(20, -10)], false)), satin({ width: 3 }))]);
design('satin_corner_90_w4', [obj('L corner', pathShape(sub([P(-20, 10), P(-20, -10), P(20, -10)], false)), satin({ width: 4 }))]);
design('satin_corner_30_w3', [obj('acute 30', pathShape(sub([P(-30, -8), P(10, 0), P(-30, 8 * 1.0 + 2.7)], false)), satin({ width: 3 }))]);
design('satin_widths', [1, 3, 6, 9].map((w, i) => obj('w' + w, pathShape(sub([P(-40, -30 + i * 20), P(40, -30 + i * 20)], false)), satin({ width: w }), i)));
design('satin_line_w1', [obj('w1', pathShape(sub([P(-40, 0), P(40, 0)], false)), satin({ width: 1 }))]);
design('satin_line_w9', [obj('w9', pathShape(sub([P(-40, 0), P(40, 0)], false)), satin({ width: 9 }))]);

// ------------------------------------------------------------------ satin border loops (centre_line)
design('loop_circle_w3', [obj('circle loop', pathShape(sub(circlePts(0, 0, 20, 128))), satin({ width: 3, centre_line: true }))]);
design('loop_rect_w4', [obj('rect loop', pathShape(sub(rectPts(-20, -15, 40, 30))), satin({ width: 4, centre_line: true }))]);
design('loop_star_w2', [obj('star loop', pathShape(sub(starPts(0, 0, 25, 11))), satin({ width: 2, centre_line: true }))]);
design('loop_bez_circle_w3', [obj('bez circle loop', pathShape(bezEllipse(0, 0, 20, 20)), satin({ width: 3, centre_line: true }))]);
design('loop_small_circle_w3', [obj('r3 circle loop', pathShape(sub(circlePts(0, 0, 3, 64))), satin({ width: 3, centre_line: true }))]);

// ------------------------------------------------------------------ auto satin (closed shapes)
design('auto_ring', [obj('ring', pathShape(sub(circlePts(0, 0, 20, 128)), sub(circlePts(0, 0, 15, 128, true))), satin())]);
const banana = []; for (let i = 0; i <= 60; i++) { const t = Math.PI * (0.15 + 0.7 * i / 60); banana.push(P(30 * Math.cos(t), -30 * Math.sin(t) + 15)); }
for (let i = 60; i >= 0; i--) { const t = Math.PI * (0.15 + 0.7 * i / 60); banana.push(P(25 * Math.cos(t), -25 * Math.sin(t) + 15 + 0)); }
design('auto_banana', [obj('crescent', pathShape(sub(banana)), satin())]);
design('auto_Y', [obj('Y', pathShape(sub([P(-15, -20), P(-10, -20), P(0, -5), P(10, -20), P(15, -20), P(2.5, 0), P(2.5, 20), P(-2.5, 20), P(-2.5, 0)])), satin())]);
design('auto_rect_50x5', [obj('rect 50x5', pathShape(sub(rectPts(-25, -2.5, 50, 5))), satin())]);
design('auto_rect_50x12', [obj('rect 50x12', pathShape(sub(rectPts(-25, -6, 50, 12))), satin())]);
design('auto_square_20', [obj('square 20', pathShape(sub(rectPts(-10, -10, 20, 20))), satin())]);
const railA = [], railB = [];
for (let i = 0; i <= 40; i++) { const t = i / 40; railA.push(P(-30 + 60 * t, -2 + 10 * Math.sin(t * Math.PI))); railB.push(P(-30 + 60 * t, 2 + 10 * Math.sin(t * Math.PI))); }
design('column_arch', [obj('column', { type: 'column', rail_a: { subpaths: [sub(railA, false)] }, rail_b: { subpaths: [sub(railB, false)] }, rungs: [] }, satin())]);

// ------------------------------------------------------------------ contour / spiral
design('contour_circle_spiral', [obj('spiral', pathShape(sub(circlePts(0, 0, 20, 128))), contour())]);
design('contour_ring_concentric', [obj('ring contour', pathShape(sub(circlePts(0, 0, 20, 128)), sub(circlePts(0, 0, 8, 96, true))), contour())]);
design('contour_star', [obj('star contour', pathShape(sub(starPts(0, 0, 25, 11))), contour())]);
design('contour_outward', [obj('outward', pathShape(sub(circlePts(0, 0, 15, 128))), contour({ inward: false }))]);

// ------------------------------------------------------------------ applique
design('applique_circle', [obj('applique', pathShape(sub(circlePts(0, 0, 25, 128))), applique())]);
design('applique_star', [obj('applique star', pathShape(sub(starPts(0, 0, 30, 14))), applique())]);

// ------------------------------------------------------------------ run / bean / manual
const spiral = []; for (let i = 0; i <= 400; i++) { const t = i / 400 * 6 * Math.PI; spiral.push(P((2 + 3 * t) * Math.cos(t), (2 + 3 * t) * Math.sin(t))); }
design('run_spiral', [obj('spiral run', pathShape(sub(spiral, false)), run())]);
design('bean_star', [obj('bean star', pathShape(sub(starPts(0, 0, 25, 11))), run({ repeats: 3 }))]);
design('manual_points', [obj('manual', { type: 'points', points: [P(0, 0), P(5, 0), P(5, 5), P(0, 5), P(0, 0), P(20, 0)] }, { type: 'manual' })]);

// ------------------------------------------------------------------ combinations (planning)
design('badge_fill_border', [
  obj('disc fill', pathShape(sub(circlePts(0, 0, 30, 160))), fill(), 0),
  obj('border', pathShape(sub(circlePts(0, 0, 30, 160))), satin({ width: 3, centre_line: true }), 1),
]);
design('badge_border_first', [
  obj('border', pathShape(sub(circlePts(0, 0, 30, 160))), satin({ width: 3, centre_line: true }), 1),
  obj('disc fill', pathShape(sub(circlePts(0, 0, 30, 160))), fill(), 0),
]);
// same colour objects far apart and close together
design('plan_same_color_spread', [
  obj('a', pathShape(sub(rectPts(-60, -10, 20, 20))), fill(), 0),
  obj('b', pathShape(sub(rectPts(40, -10, 20, 20))), fill(), 0),
  obj('c', pathShape(sub(rectPts(-10, -10, 20, 20))), fill(), 0),
  obj('d', pathShape(sub(rectPts(10.5, -10, 20, 20))), fill(), 0),
]);
// alternating colours that auto-sequence could group
design('plan_alternating_colors', [0, 1, 0, 1, 0, 1].map((t, i) => obj('o' + i, pathShape(sub(circlePts(-50 + i * 20, 0, 6, 64))), fill(), t)));
// travel threshold: gap 1.5 mm between same colour runs
design('plan_travel', [
  obj('r1', pathShape(sub([P(-30, 0), P(-1, 0)], false)), run(), 0),
  obj('r2', pathShape(sub([P(0.5, 0), P(30, 0)], false)), run(), 0),
  obj('r3', pathShape(sub([P(30, 1.8), P(0, 1.8)], false)), run(), 0),
]);

// ------------------------------------------------------------------ lettering (.kas only: arc / circle)
const text = (t, o = {}) => ({ type: 'text', text: t, font: { source: 'builtin', name: 'kasnak-sans' }, height_mm: 10, letter_spacing: 0, line_spacing: 1.3, baseline: { type: 'straight' }, align: 'center', glyph_stitch: 'auto', weight: 1, ...o });
for (const font of ['kasnak-sans', 'kasnak-block']) {
  design(`text_arc_${font}`, [obj('arc', text('EMBROIDERY KASNAK', { font: { source: 'builtin', name: font }, height_mm: 8, baseline: { type: 'arc', radius: 40, clockwise: true } }), satin())]);
  design(`text_arc_ccw_${font}`, [obj('arc ccw', text('bottom arc text', { font: { source: 'builtin', name: font }, height_mm: 8, baseline: { type: 'arc', radius: 40, clockwise: false } }), satin())]);
  design(`text_circle_${font}`, [obj('circle', text('ROUND AND ROUND WE GO * ', { font: { source: 'builtin', name: font }, height_mm: 6, baseline: { type: 'circle', radius: 30 } }), satin())]);
}
design('text_weight_heavy', [obj('heavy', text('Bold Ağ', { height_mm: 12, weight: 2.0 }), satin())]);
design('text_multiline', [obj('lines', text('Line one\nLine two\n\nLine four', { height_mm: 8, align: 'left' }), satin())]);
design('text_arc_tiny_radius', [obj('tight arc', text('ABCDEFGHIJ', { height_mm: 10, baseline: { type: 'arc', radius: 6, clockwise: true } }), satin())]);

console.log('designs written to', OUT, fs.readdirSync(OUT).length);
