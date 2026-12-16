// Extra artwork for the website: one leaf in eight stitch types, and a flat picture to digitize.
import fs from 'node:fs';
const here = new URL('.', import.meta.url);
let src = fs.readFileSync(new URL('motifs.mjs', here), 'utf8');
const cut = src.indexOf('const only=');
const tail = src.slice(cut);
src = src.slice(0, cut) + `
for (const n of Object.keys(M)) delete M[n];
const U = 3.1, leafAt = (d) => flat(d).map(([x, y]) => [+((x - 16.2) * U).toFixed(3), +((y - 15.6) * U).toFixed(3)]);
const upper = 'M9.6 23.4 C 6 16.2 11.6 10.4 18 9.8 C 21 9.5 23.4 8.4 25.6 6.4', lower = ' C 23.6 9.4 23.3 11.8 22.4 14.8 C 20.6 21 16.2 24.6 9.6 23.4';
const whole = leafAt(upper + lower).slice(0, -1), up = leafAt(LEAF.up), lo = leafAt(LEAF.lo);
const stemL = leafAt('M10.2 22.6 C 8.8 24.6 8 25.8 6.6 27.2'), rib = leafAt('M10.2 22.5 C 14.5 15.9 20 12.3 24.4 7.7');
const veins = ['M12.6 18.6 C 11.4 16.8 11.2 14.6 12 12.8', 'M15.6 15.4 C 14.9 13.8 15.2 12.2 16.2 10.8', 'M13.6 17.7 C 15.6 19.2 17.6 19.6 19.6 19.2', 'M17.2 14 C 18.8 15 20.4 15.2 21.9 14.8'].map(leafAt);
const Z = (stitch, params = {}, color = 'nar') => ({ shape: 'polygon', points: whole, color: C[color], stitch, params });
M.l_tatami = [F(up, 'nar', -14, .42), F(lo, 'deep', 106, .42), S(stemL, 'deep', 2.2)];
M.l_contour = [Z('contour', { spacing: .5 }), S(stemL, 'deep', 2.2)];
M.l_satin = [S([...whole, whole[0]].slice(0, 29), 'nar', 4.4), S([...whole.slice(28), whole[0]], 'nar', 4.4), S(rib, 'nar', 3), ...veins.map((v) => S(v, 'nar', 2.2)), S(stemL, 'nar', 3)];
M.l_run = [R([...whole, whole[0]], 'nar', 'run', { stitch_length: 2.4 }), R(rib, 'nar', 'run', {}), ...veins.map((v) => R(v, 'nar', 'run', {})), R(stemL, 'nar', 'run', {})];
M.l_bean = [R([...whole, whole[0]], 'nar', 'bean', {}), R(rib, 'nar', 'bean', {}), ...veins.map((v) => R(v, 'nar', 'bean', {})), R(stemL, 'nar', 'bean', {})];
M.l_cross = [Z('cross')];
M.l_stipple = [R([...whole, whole[0]], 'deep', 'bean', {}), Z('stipple')];
M.l_stem = [R([...whole, whole[0]], 'nar', 'stem', {}), R(rib, 'nar', 'stem', {}), ...veins.map((v) => R(v, 'nar', 'stem', {})), R(stemL, 'nar', 'stem', {})];
`;
// same helpers as motifs.mjs, other artwork: write the combined script beside it and run that
const gen = new URL('leaves.gen.mjs', here);
fs.writeFileSync(gen, src + tail);
await import(gen);
