// Kasnak QA (AGPL-3.0-or-later): designs that must trigger (or not) validation findings.
//   node tests/qa/gen_validation.js && kasnak info tests/qa/designs/val_*.kas --json
'use strict';
const fs = require('fs'); const path = require('path'); const crypto = require('crypto');
const OUT = path.join(__dirname, 'designs');
const rect = (x, y, w, h) => ({ type: 'path', path: { subpaths: [{ nodes: [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(([a, b]) => ({ p: { x: a, y: b } })), closed: true }] } });
const o = (shape, stitch, thread = 0, more = {}) => ({ id: crypto.randomUUID(), name: stitch.type, thread, shape, stitch, ...more });
const d = (name, objects, settings = {}) => fs.writeFileSync(path.join(OUT, name + '.kas'), JSON.stringify({ meta: { name }, settings: { machine: 'generic-vp3', ...settings }, palette: [{ color: '#c8102e', name: 'Red' }, { color: '#0047ab', name: 'Blue' }], objects }, null, 1));
// expected: density_too_high
d('val_density_4_layers', [0, 1, 2, 3].map((i) => o(rect(-10, -10, 20, 20), { type: 'fill', angle_deg: 45 * i })));
// expected: tiny_object
d('val_tiny_0_5mm', [o(rect(-0.25, -0.25, 0.5, 0.5), { type: 'fill' })]);
// expected: outside_hoop (fits 100x100 but off-centre) with hoop 100x100
d('val_outside_hoop', [o(rect(20, 20, 50, 50), { type: 'fill' })], { hoop: '100x100' });
// expected: hoop_too_small
d('val_hoop_too_small', [o(rect(-60, -60, 120, 120), { type: 'fill' })], { hoop: '100x100' });
// expected: satin_too_wide (open path width 9)
d('val_satin_wide', [o({ type: 'path', path: { subpaths: [{ nodes: [{ p: { x: -20, y: 0 } }, { p: { x: 20, y: 0 } }], closed: false }] } }, { type: 'satin', width: 9 })]);
// expected: thread_out_of_range
d('val_thread_oor', [o(rect(-10, -10, 20, 20), { type: 'fill' }, 7)]);
// expected: stitch_too_short (manual points 0.1 mm apart)
d('val_manual_short', [o({ type: 'points', points: [{ x: 0, y: 0 }, { x: 0.1, y: 0 }, { x: 0.2, y: 0 }, { x: 5, y: 0 }] }, { type: 'manual' })]);
// expected: too_many_color_changes (alternating, non-overlapping)
d('val_colors_alternating', [0, 1, 0, 1].map((t, i) => o(rect(-40 + i * 20, -5, 10, 10), { type: 'fill' }, t)));
// expected: NO density warning: fill + satin border (normal)
d('val_fill_border_ok', [o(rect(-20, -20, 40, 40), { type: 'fill' }), o(rect(-20, -20, 40, 40), { type: 'satin', width: 3, centre_line: true }, 1)]);
// expected: object_failed (text with missing system font)
d('val_missing_font', [o({ type: 'text', text: 'Hi', font: { source: 'system', family: 'No Such Font QA' }, height_mm: 10 }, { type: 'satin' })]);
console.log('ok');
