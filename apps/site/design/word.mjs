// Re-exports the wordmark so the letters sew left to right: one letter at a time, joined by jumps.
import fs from 'node:fs';
import { open } from './mcp.mjs';
import { readExp } from '../src/exp.ts';
const d = process.cwd().replace(/\\/g, '/');
const source = decodeURIComponent(new URL('word.kas', import.meta.url).pathname).replace(/^\/(?=[A-Z]:)/, '');
const k = await open();
await k.call('open_file', { path: source });
const all = JSON.parse((await k.call('list_objects')).text).objects;
const letters = all.filter((x) => x.color === '#b7233a').sort((a, b) => a.bounds[0] - b.bounds[0]);
const jump = (dx, dy) => { const o = []; const n = Math.max(1, Math.ceil(Math.max(Math.abs(dx), Math.abs(dy)) / 120)); let x = 0, y = 0; for (let i = 1; i <= n; i++) { const a = Math.round(dx * i / n) - x, b = Math.round(dy * i / n) - y; x += a; y += b; o.push(0x80, 4, a & 255, b & 255); } return Buffer.from(o); };
const parts = [];
for (const l of letters) {
  await k.call('open_file', { path: source });
  const now = JSON.parse((await k.call('list_objects')).text).objects;
  const keep = now.find((x) => x.bounds[0] === l.bounds[0] && x.size[1] > 5);
  await k.call('delete_objects', { ids: now.filter((x) => x !== keep).map((x) => x.id) });
  await k.call('export_design', { format: 'exp', path: d + '/letter.exp', overwrite: true });
  const b = fs.readFileSync('letter.exp'), st = readExp(new Uint8Array(b)).st;
  parts.push(b, jump(-st[st.length - 3 + 0], st[st.length - 2]));
  console.log(l.bounds[0], st.length / 5);
}
k.close();
fs.writeFileSync('word.exp', Buffer.concat(parts));
const r = readExp(new Uint8Array(fs.readFileSync('word.exp')));
console.log('joined', r.st.length / 5, r.w, r.h, r.x0, r.y0);
