// Every app icon from two 1024 px pictures in src-tauri/icons/: kasnak-icon-1024.png (the stitched logo) for
// 70 px and up, kasnak-icon-small-1024.png (only hoop and leaf) below, where the details turn to mush.
//   pnpm --filter @kasnak/desktop exec node scripts/icons.mjs
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const icons = resolve(dirname(fileURLToPath(import.meta.url)), '../src-tauri/icons');
const web = resolve(icons, '../../../web/public/icons');
const cli = createRequire(import.meta.url).resolve('@tauri-apps/cli/tauri.js');
const tmp = mkdtempSync(join(tmpdir(), 'kasnak-icons-'));
const run = (source, name, ...args) => {
  const out = join(tmp, name);
  execFileSync(process.execPath, [cli, 'icon', join(icons, source), '-o', out, ...args], { stdio: ['ignore', 'ignore', 'inherit'] });
  return out;
};

try {
  const big = run('kasnak-icon-1024.png', 'big', '--ios-color', '#FBF6EA');
  const small = run('kasnak-icon-small-1024.png', 'small');
  const pngs = { '32x32': small, '64x64': small, Square30x30Logo: small, Square44x44Logo: small, StoreLogo: small };
  for (const n of ['128x128', '128x128@2x', 'Square71x71Logo', 'Square89x89Logo', 'Square107x107Logo', 'Square142x142Logo', 'Square150x150Logo', 'Square284x284Logo', 'Square310x310Logo', 'icon']) pngs[n] = big;
  for (const [n, from] of Object.entries(pngs)) copyFileSync(join(from, `${n}.png`), join(icons, `${n}.png`));

  // .ico: a 6-byte head, 16 bytes per size (byte 0: width, 0 = 256; length at 8, offset at 12), then the pictures.
  const ico = (dir) => {
    const b = readFileSync(join(dir, 'icon.ico'));
    return Array.from({ length: b.readUInt16LE(4) }, (_, i) => b.subarray(6 + 16 * i, 22 + 16 * i)).map((e) => ({ size: e[0] || 256, head: Buffer.from(e), data: b.subarray(e.readUInt32LE(12), e.readUInt32LE(12) + e.readUInt32LE(8)) }));
  };
  const layers = [...ico(small).filter((e) => e.size < 70), ...ico(big).filter((e) => e.size >= 70)];
  let at = 6 + 16 * layers.length;
  for (const e of layers) { e.head.writeUInt32LE(at, 12); at += e.data.length; }
  const head = Buffer.from([0, 0, 1, 0, layers.length, 0]);
  writeFileSync(join(icons, 'icon.ico'), Buffer.concat([head, ...layers.map((e) => e.head), ...layers.map((e) => e.data)]));

  // .icns: "icns" + length, then type (4) + length (4) + picture for each size.
  const icns = (dir) => {
    const b = readFileSync(join(dir, 'icon.icns')), out = [];
    for (let i = 8; i < b.length; i += b.readUInt32BE(i + 4)) out.push({ type: b.toString('latin1', i, i + 4), raw: b.subarray(i, i + b.readUInt32BE(i + 4)) });
    return out;
  };
  const tiny = ['is32', 's8mk', 'il32', 'l8mk', 'icp4', 'icp5', 'icp6', 'ic11', 'ic12']; // 16 to 64 px
  const from = new Map(icns(small).map((e) => [e.type, e.raw]));
  const parts = icns(big).map((e) => (tiny.includes(e.type) ? from.get(e.type) : e.raw));
  const size = Buffer.alloc(4);
  size.writeUInt32BE(8 + parts.reduce((n, p) => n + p.length, 0));
  writeFileSync(join(icons, 'icon.icns'), Buffer.concat([Buffer.from('icns'), size, ...parts]));

  // Web edition (maskable-512.png is drawn by hand: the logo at 72 % on its cloth colour).
  const sizes = run('kasnak-icon-1024.png', 'web', '--png', '192', '--png', '512');
  for (const n of [192, 512]) copyFileSync(join(sizes, `${n}x${n}.png`), join(web, `icon-${n}.png`));
  copyFileSync(join(big, 'ios/AppIcon-60x60@3x.png'), join(web, 'apple-touch-icon.png'));
  console.log(`icons written: .ico ${layers.map((e) => e.size).join(' ')}; .icns ${icns(big).map((e) => e.type).join(' ')}`);
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
