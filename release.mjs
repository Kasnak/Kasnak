// The release build (shrunk by R8, no DevTools): start, open from another app, share, through the screen reader's tree.
import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
const PKG = 'org.kasnak.app';
const adb = (...a) => execFileSync('adb', a, { maxBuffer: 1 << 28 });
const sh = (cmd) => adb('shell', cmd).toString();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const shot = (name) => writeFileSync(`out/release-${name}.png`, adb('exec-out', 'screencap', '-p'));
function nodes() {
  sh('uiautomator dump /sdcard/u.xml');
  return [...sh('cat /sdcard/u.xml').matchAll(/<node [^>]*>/g)].map(([s]) => {
    const g = (k) => new RegExp(` ${k}="([^"]*)"`).exec(s)?.[1] ?? '';
    const [a, b, c, d] = g('bounds').match(/\d+/g)?.map(Number) ?? [0, 0, 0, 0];
    return { text: g('text') || g('content-desc'), pkg: g('package'), x: (a + c) / 2, y: (b + d) / 2 };
  });
}
async function until(what, f, ms = 40000) {
  const end = Date.now() + ms;
  for (;;) {
    let v = null; try { v = f(); } catch {}
    if (v) return v;
    if (Date.now() > end) throw new Error(`waited for ${what}; seen: ${nodes().map((n) => n.text).filter(Boolean).slice(0, 40).join(' | ')}`);
    await sleep(800);
  }
}
const tap = async (re) => { const n = await until(String(re), () => nodes().findLast((v) => re.test(v.text))); sh(`input tap ${n.x} ${n.y}`); await sleep(1500); };
adb('install', '-r', process.argv[2]);
sh('logcat -c');
adb('push', 'apps/site/design/word.kas', '/sdcard/Download/word.kas');
sh('content call --uri content://media --method scan_volume --arg external_primary || true');
await sleep(2000);
const media = /_id=(\d+)/.exec(sh(`content query --uri content://media/external/file --projection _id --where "_display_name='word.kas'"`))[1];
sh(`am start -W -n ${PKG}/.MainActivity`);
await until('the welcome window', () => nodes().find((n) => /^Skip/.test(n.text)), 60000);
shot('start');
await tap(/^Skip/);
await sleep(2000);
shot('empty');
sh(`am start -a android.intent.action.VIEW -d content://media/external/file/${media} -t application/octet-stream --grant-read-uri-permission -n ${PKG}/.MainActivity`);
await sleep(5000);
shot('opened');
for (const re of [/^(Not now|Close)$/]) { const n = nodes().findLast((v) => re.test(v.text)); if (n) { sh(`input tap ${n.x} ${n.y}`); await sleep(1500); } }
shot('ready');
await tap(/^Export/);
shot('export');
await tap(/^Share/);
await sleep(2500);
shot('share');
const seen = nodes().filter((v) => v.pkg !== PKG && v.text).map((v) => v.text);
const crash = sh('logcat -d -b crash');
console.log('share sheet:', seen.slice(0, 12).join(' | '));
console.log('crash log:', crash.trim() || 'empty');
if (!seen.some((t) => /\.(dst|pes|vp3|jef|exp)/i.test(t)) && !seen.length) process.exit(1);
if (crash.includes(PKG)) process.exit(1);
