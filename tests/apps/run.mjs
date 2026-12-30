// Runs the scenarios with touch on one platform:
//   node tests/apps/run.mjs browser [phone small tablet]   a headless Chromium with the web engine, on any computer
//   node tests/apps/run.mjs android [--apk=kasnak.apk]     the real app on a connected emulator or device (adb)
//   node tests/apps/run.mjs ios <simulator id> --app=<Kasnak.app>   the real app in the iOS simulator (Mac)
// --only=<words of a scenario's name>   --files=tools,windows   --upright | --sideways   --times=3   --url=<running dev server>
import { spawn } from 'node:child_process';
import { mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { until } from './page.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2).filter((a) => !a.startsWith('--'));
const flag = (name) => process.argv.find((a) => a === `--${name}` || a.startsWith(`--${name}=`))?.replace(/^--\w+=?/, '');
const [kind = 'browser', ...names] = args;
const out = resolve(flag('out') ?? join(here, 'out', kind));
mkdirSync(out, { recursive: true });

const only = flag('only') && new RegExp(flag('only'), 'i');
const files = readdirSync(join(here, 'scenarios')).filter((f) => f.endsWith('.mjs') && (!flag('files') || flag('files').split(',').includes(f.slice(0, -4)))).sort();
const all = (await Promise.all(files.map(async (f) => (await import(pathToFileURL(join(here, 'scenarios', f)))).default.map((s) => ({ ...s, file: f.replace('.mjs', '') }))))).flat();

let server;
async function devServer() {
  if (flag('url')) return flag('url');
  const port = 5197;
  server = spawn('pnpm', ['--filter', '@kasnak/web', 'exec', 'vite', '--port', String(port), '--strictPort'], { cwd: resolve(here, '../..'), shell: true, stdio: 'ignore', detached: process.platform !== 'win32' });
  const url = `http://localhost:${port}/`;
  await until('the dev server', async () => (await fetch(url)).ok, 90000);
  return url;
}
function stopServer() {
  if (!server) return;
  if (process.platform === 'win32') spawn('taskkill', ['/pid', String(server.pid), '/t', '/f'], { stdio: 'ignore' });
  else process.kill(-server.pid);
}

const apps = [];
if (kind === 'browser') {
  const { openBrowser } = await import('./browser.mjs');
  const url = await devServer();
  for (const d of names.length ? names : ['phone', 'small', 'tablet']) apps.push(() => openBrowser(url, d));
} else if (kind === 'android') {
  const { openAndroid } = await import('./android.mjs');
  apps.push(() => openAndroid({ apk: flag('apk') }));
} else if (kind === 'ios') {
  const { openIos } = await import('./ios.mjs');
  for (const id of names) apps.push(() => openIos(id, { apk: flag('app') }));
} else throw new Error(`unknown platform ${kind}`);

const ways = flag('upright') !== undefined ? [false] : flag('sideways') !== undefined ? [true] : [false, true];
const results = [];
for (let round = 1; round <= Number(flag('times') || 1); round++)
  for (const open of apps) {
    const app = await open();
    for (const sideways of ways)
      for (const s of all) {
        if (only && !only.test(s.name)) continue;
        if (s.on && !s.on.includes(app.kind)) continue;
        if (s.keyboard && !app.keyboard) continue; // no real keyboard can be connected to a simulator
        if ((s.upright && sideways) || (s.sideways && !sideways)) continue;
        if (s.broken) { console.log(`SKIP [${app.device}] ${s.file}: ${s.name}: ${s.broken}`); continue; }
        const where = `${app.device} ${sideways ? 'sideways' : 'upright'}`;
        const began = Date.now();
        let error = null;
        let note = '';
        app.shots = join(out, `${where} ${s.name}`.replace(/\W+/g, '-').slice(0, 90));
        try {
          await app.start({ sideways, ...s.start });
          note = (await s.run(app)) ?? '';
          if (app.errors.length) throw new Error(`errors in the page: ${app.errors.join(' / ').slice(0, 400)}`);
        } catch (e) {
          error = e;
          try { await app.shot(`${app.shots}-FAIL.png`); } catch { /* the app is gone */ }
        }
        results.push({ round, where, file: s.file, name: s.name, ok: !error, seconds: Math.round((Date.now() - began) / 1000), note, error: error?.message });
        console.log(`${error ? 'FAIL' : 'PASS'} [${where}] ${s.file}: ${s.name} (${results.at(-1).seconds} s)${error ? `\n     ${[...error.message.split('\n').slice(0, 20), ...(error.stack ?? '').split('\n').filter((l) => /^ +at .*scenarios/.test(l)).slice(0, 2)].join('\n     ')}` : note ? `: ${note}` : ''}`);
        writeFileSync(join(out, 'results.json'), JSON.stringify(results, null, 1));
      }
    await app.close();
  }
stopServer();
const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} of ${results.length} passed${failed.length ? '; failed:\n' + failed.map((f) => `  [${f.where}] ${f.name}: ${f.error}`).join('\n') : ''}`);
process.exit(failed.length || !results.length ? 1 : 0); // nothing has run: a wrong name
