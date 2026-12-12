// Kasnak QA (AGPL-3.0-or-later): render a region of a JEF/DST/EXP file with tests/qa/lib/raster.js.
//   node tests/qa/view.js file.jef out.png x0 y0 x1 y1 [ppm] [seq|block] [i0 i1]
'use strict';
const io = require('./lib/stitchio');
const { render } = require('./lib/raster');
const [file, out, x0, y0, x1, y1, ppm, mode, i0, i1] = process.argv.slice(2);
const d = io.decodeFile(file);
const r = render(d.cmds, { x0: +x0, y0: +y0, x1: +x1, y1: +y1 }, out, { ppm: +(ppm || 30), mode: mode || 'seq', range: i0 ? [+i0, +i1] : undefined });
console.log(out, r, 'cmds', d.cmds.length);
