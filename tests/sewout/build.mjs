// Builds the Pfaff test design (PLAN.md §13.3) with the real engine, through kasnak-mcp.
//   node tests/sewout/build.mjs <kasnak-mcp exe>
// Writes pfaff-test-1.{kas,vp3} (the patches) and pfaff-test-2-no-cut.{kas,vp3} (three small squares
// for the empty middle: same hooping, no cut commands, a long move and a colour change), plus a
// picture of the first for checklist.html. checklist.html (print it to checklist.pdf) says what to look at.
// Both designs are centred on the hoop, so they line up even if the machine re-centres a file.
import { spawn } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const BLUE = '#0047ab';
const RED = '#c8102e';

async function open(exe) {
  const p = spawn(exe, [], { stdio: ['pipe', 'pipe', 'inherit'] });
  const waiting = new Map();
  let last = 0;
  createInterface({ input: p.stdout }).on('line', (l) => {
    const m = l.trim() ? JSON.parse(l) : {};
    waiting.get(m.id)?.(m);
  });
  const send = (o) => p.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', ...o })}\n`);
  const rpc = (method, params) =>
    new Promise((ok, fail) => {
      const id = ++last;
      waiting.set(id, (m) => (m.error ? fail(new Error(JSON.stringify(m.error))) : ok(m.result)));
      send({ id, method, params });
    });
  await rpc('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'sewout', version: '1' } });
  send({ method: 'notifications/initialized' });
  return {
    close: () => p.stdin.end(),
    async call(name, args = {}) {
      const r = await rpc('tools/call', { name, arguments: args });
      const text = r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n');
      if (r.isError) throw new Error(`${name}: ${text}`);
      return { text, image: r.content.find((c) => c.type === 'image')?.data };
    },
  };
}

/** Settings, export and checks shared by both files. */
async function finish(k, name) {
  for (const format of ['kas', 'vp3']) await k.call('export_design', { format, path: join(here, `${name}.${format}`), overwrite: true });
  console.log(`\n== ${name}\n${(await k.call('review_design')).text}\n${(await k.call('get_cuts')).text.slice(0, 160)}`);
}
const settings = { machine: 'pfaff-creative-1.5', hoop: 'creative-240x150', fabric: 'woven-cotton', fabric_color: '#ffffff', sew_as_listed: true };

const k = await open(process.argv[2]);
const shape = (o) => k.call('add_shape', { color: BLUE, ...o });
const text = (t, x, y, height_mm, o = {}) => k.call('add_text', { text: t, x, y, height_mm, color: BLUE, align: 'left', ...o });
/** Patch number, run stitch. */
const number = (n, x, y) => text(String(n), x, y, 5, { font: 'kasnak-line', glyph_stitch: 'run', name: `no ${n}` });
/** Vertical satin column 20 mm long. */
const column = (x, y, width, params, name) => shape({ shape: 'line', points: [[x, y - 10], [x, y + 10]], stitch: 'satin', params: { width, ...params }, name });
const square = (x, y, params, name) => shape({ shape: 'rect', x, y, width: 20, height: 20, stitch: 'fill', params, name });

await k.call('set_design_settings', { ...settings, name: 'Pfaff test 1' });

// Corner crosses: 224 x 130 mm apart as drawn, so they show how much the fabric drew in.
for (const [x, y] of [[-112, -65], [112, -65], [112, 65], [-112, 65]])
  await shape({ shape: 'line', points: [[x - 3, y], [x + 3, y], [x, y], [x, y - 3], [x, y + 3]], stitch: 'run', name: 'corner' });

const R1 = -48;
// 1: satin density, 4 mm columns.
await number(1, -104, R1 + 18);
for (const [i, spacing] of [0.32, 0.36, 0.4, 0.44, 0.48].entries()) await column(-102 + i * 8, R1, 4, { spacing }, `1 satin spacing ${spacing}`);
// 2: satin width, default settings (from 7 mm the stitch is split).
await number(2, -58, R1 + 18);
for (const [x, w] of [[-57, 1.5], [-51, 3], [-43, 5], [-33, 7], [-21, 9]]) await column(x, R1, w, {}, `2 satin width ${w}`);
// 3: fill density.
await number(3, -8, R1 + 18);
for (const [i, spacing] of [0.35, 0.4, 0.45, 0.5].entries()) await square(2 + i * 25, R1, { spacing }, `3 fill spacing ${spacing}`);

const R2 = 0;
// 4: direction of the fill underlay: left the default (across the top rows), right along them.
await number(4, -104, R2 + 18);
await square(-94, R2, {}, '4 underlay across');
await square(-69, R2, {}, '4 underlay along');
// 5: fill with a hole (the seam between its parts, D-103).
await number(5, -50, R2 + 18);
await k.call('import_svg', { svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 22 22" width="22mm" height="22mm"><path fill="${BLUE}" fill-rule="evenodd" d="M0 11a11 11 0 1 0 22 0a11 11 0 1 0-22 0zM6.5 11a4.5 4.5 0 1 0 9 0a4.5 4.5 0 1 0-9 0z"/></svg>`, width_mm: 22, center: true });
const ring = JSON.parse((await k.call('get_design')).text).design.objects.at(-1).id;
await k.call('set_params', { ids: [ring], params: { name: '5 hole' } });
await k.call('set_thread', { ids: [ring], palette_index: 3 }); // the import adds its own blue
await k.call('transform', { ids: [ring], dx: -39, dy: R2 });
// 6: pull compensation: round fills with horizontal rows; the red outline is sewn on the drawn edge.
await number(6, 28, R2 + 18);
const pulls = [[38, 0], [63, 0.2], [88, 0.4]];
for (const [x, pull_comp] of pulls) await shape({ shape: 'ellipse', x, y: R2, width: 20, height: 20, stitch: 'fill', params: { angle_deg: 0, pull_comp }, name: `6 pull ${pull_comp}` });

const R3 = 46;
// 7: small to large satin lettering (12 mm makes a 7-layer spot, run letters over 8 mm 0.1 mm stitches); 8: run and outline lettering; 9: radial fill.
await number(7, -104, R3 + 16);
await text('Kasnak 14', -94, R3 - 2, 14);
await text('Kasnak 8', -94, R3 + 14, 8);
await text('Kasnak 5', -44, R3 + 14, 5, { font: 'kasnak-small' });
await number(8, 2, R3 + 16);
await text('Kasnak', 12, R3 - 4, 8, { font: 'kasnak-line', glyph_stitch: 'run' });
await text('Kasnak', 12, R3 + 14, 12, { glyph_stitch: 'outline' });
await number(9, 74, R3 + 16);
await shape({ shape: 'ellipse', x: 92, y: R3, width: 22, height: 22, stitch: 'fill', params: { radial_centre: true }, name: '9 radial' });

// Second thread: the outlines of patch 6.
for (const [x] of pulls) await shape({ shape: 'ellipse', x, y: R2, width: 20, height: 20, stitch: 'run', color: RED, name: '6 outline' });

// Patch 4, right: the default underlay (FILL_EDGE_V2, FILL_ROWS_V2 in kasnak-stitch), rows turned 90°.
const { design } = JSON.parse((await k.call('get_design')).text);
const along = design.objects.find((o) => o.name === '4 underlay along');
along.underlay = {
  mode: 'manual',
  layers: [
    { kind: 'edge_run', spacing: 2, stitch_length: 2, inset: 0.1, angle_offset_deg: 90 },
    { kind: 'tatami', spacing: 1.5, stitch_length: 5.5, inset: 0.5, angle_offset_deg: 0 },
  ],
};
await k.call('apply_command', { command: { type: 'update_object', object: along } });
writeFileSync(join(here, 'pfaff-test-1.png'), Buffer.from((await k.call('render_preview', { size_px: 1600 })).image, 'base64'));
await finish(k, 'pfaff-test-1');
k.close();

// Second file: the same machine without cut commands, three squares in the empty middle: red left, a long
// move (14 mm; professional VP3 files leave the cut there to the machine), red right, then blue between.
const k2 = await open(process.argv[2]);
await k2.call('set_design_settings', { ...settings, name: 'Pfaff test 2 no cut' });
await k2.call('set_design_settings', { custom_machine: { based_on: 'pfaff-creative-1.5', model: 'Creative 1.5 (no cuts)', trimmer: false, trim_mode: 'none' } });
await k2.call('set_design_settings', { hoop: 'creative-240x150' });
await k2.call('add_shape', { shape: 'rect', x: -12, y: 0, width: 10, height: 10, stitch: 'fill', color: RED, name: 'first' });
await k2.call('add_shape', { shape: 'rect', x: 12, y: 0, width: 10, height: 10, stitch: 'fill', color: RED, name: 'second' });
await k2.call('add_shape', { shape: 'rect', x: 0, y: 0, width: 8, height: 10, stitch: 'fill', color: BLUE, name: 'third' });
await finish(k2, 'pfaff-test-2-no-cut');
k2.close();
