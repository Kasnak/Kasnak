// Write the update feed (`latest.json`, PLAN.md D-68) for a signed release build, and check every
// signature against the public key in tauri.conf.json before anything is published.
//
//   node apps/desktop/scripts/updater-feed.mjs <target dir> [--base-url <url>] [--notes <text>] [--config <json>]
//
// <target dir> is the CARGO_TARGET_DIR of the release build (it holds release/bundle/nsis/). Two
// Windows entries:
// - `windows-x86_64`: the setup (signed by `tauri build`), read by Kasnak 0.7.3 / 0.7.4;
// - `windows-x86_64-files`: `<product>_<version>_x64-files.zip`, only the program files (what the
//   setup puts in Kasnak's folder besides uninstall.exe; src-tauri/src/file_update.rs), taken from
//   where the setup took them (release/ and build-native.mjs's copies). This script zips and signs
//   it with `tauri signer sign` (TAURI_SIGNING_PRIVATE_KEY: the key or a path to it;
//   TAURI_SIGNING_PRIVATE_KEY_PASSWORD), bound to the version.
// The files are expected at <base-url>/<name>; the default base URL is the GitHub release of this
// version. Publish the setup, the zip, their .sig files and latest.json together (latest.json last).
// --config: the file given to `tauri build --config` (test builds: product name, version, test key).

import { execFileSync } from 'node:child_process';
import { createHash, createPublicKey, verify } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const appDir = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const baseConf = JSON.parse(readFileSync(join(appDir, 'src-tauri/tauri.conf.json'), 'utf8'));

/** Lines of a base64-wrapped minisign text (tauri .sig files and public keys). */
const lines = (b64) => Buffer.from(b64.trim(), 'base64').toString('utf8').split('\n').map((l) => l.trim());
const ED25519_SPKI = Buffer.from('302a300506032b6570032100', 'hex');

/** Does `sigB64` (a tauri .sig file) sign `data` with the minisign key `pubB64`? */
export function verifyMinisign(data, sigB64, pubB64) {
  const pub = Buffer.from(lines(pubB64)[1], 'base64'); // "Ed" + key id (8) + key (32)
  const [, sigLine, trustedLine, globalLine] = lines(sigB64);
  const sig = Buffer.from(sigLine, 'base64'); // "ED" (prehashed) or "Ed" + key id (8) + signature (64)
  if (pub.length !== 42 || sig.length !== 74 || !sig.subarray(2, 10).equals(pub.subarray(2, 10))) return false;
  const key = createPublicKey({ key: Buffer.concat([ED25519_SPKI, pub.subarray(10)]), format: 'der', type: 'spki' });
  const alg = sig.subarray(0, 2).toString('latin1');
  const message = alg === 'ED' ? createHash('blake2b512').update(data).digest() : data;
  if (!verify(null, message, key, sig.subarray(10))) return false;
  const trusted = Buffer.from(trustedLine.replace(/^trusted comment: /, ''), 'utf8');
  return verify(null, Buffer.concat([sig.subarray(10), trusted]), key, Buffer.from(globalLine, 'base64'));
}

/** Folder of each program file as the setup packs it: the whole files zip (FILES in file_update.rs). */
const programFiles = (exeDir) => ({
  'kasnak-desktop.exe': exeDir,
  'kasnak-mcp.exe': join(appDir, 'src-tauri', 'sidecar'), // build-native.mjs copies, packed by installer-hooks.nsh
  'kasnak_thumbnail.dll': join(appDir, 'src-tauri', 'windows'),
});

/** Zip the program files into `zip` and sign it (writes `<zip>.sig`). */
function makeFilesZip(targetDir, zip, version) {
  // The setup packs release/kasnak-desktop.exe with Tauri's bundle-type marker set to NSIS, and
  // `tauri build` puts the unmarked exe back afterwards: mark a copy the same way, so the zip holds
  // the very bytes the setup installs.
  const exe = readFileSync(join(targetDir, 'release', 'kasnak-desktop.exe'));
  const marker = '__TAURI_BUNDLE_TYPE_VAR_';
  const at = exe.indexOf(marker + 'UNK');
  if (at < 0 || exe.indexOf(marker, at + 1) >= 0) throw new Error('kasnak-desktop.exe: Tauri bundle-type marker not found exactly once');
  exe.write('NSS', at + marker.length, 'latin1');
  const exeDir = join(dirname(zip), 'files-exe');
  mkdirSync(exeDir, { recursive: true });
  writeFileSync(join(exeDir, 'kasnak-desktop.exe'), exe);
  const files = Object.entries(programFiles(exeDir));
  for (const [f, dir] of files) if (!existsSync(join(dir, f))) throw new Error(`${join(dir, f)} is missing: build first`);
  // Windows' own bsdtar (not Git's tar): -a picks zip (deflate) from the name.
  execFileSync(join(process.env.SystemRoot ?? 'C:/Windows', 'System32', 'tar.exe'), ['-a', '-c', '-f', zip, ...files.flatMap(([f, dir]) => ['-C', dir, f])]);
  rmSync(exeDir, { recursive: true });
  sign(zip, version);
}

/** Sign `file` with the update key, bound to `version` (writes `<file>.sig`). */
function sign(file, version) {
  // `signer sign` takes the key text in TAURI_SIGNING_PRIVATE_KEY; `tauri build` also takes a path there.
  const env = { ...process.env };
  const key = env.TAURI_SIGNING_PRIVATE_KEY ?? '';
  const keyArgs = key && existsSync(key) ? ['-f', key] : [];
  if (keyArgs.length) delete env.TAURI_SIGNING_PRIVATE_KEY;
  const cli = createRequire(import.meta.url).resolve('@tauri-apps/cli/tauri.js');
  execFileSync(process.execPath, [cli, 'signer', 'sign', ...keyArgs, '--app-version', version, file], { env, stdio: ['ignore', 'ignore', 'inherit'] });
}

function main(argv) {
  const opt = (name) => {
    const i = argv.indexOf(name);
    return i >= 0 ? argv[i + 1] : undefined;
  };
  const targetDir = argv[0];
  if (!targetDir || targetDir.startsWith('--')) throw new Error('usage: updater-feed.mjs <target dir> [--base-url <url>] [--notes <text>] [--config <json>]');
  const over = opt('--config') ? JSON.parse(readFileSync(opt('--config'), 'utf8')) : {};
  const conf = { ...baseConf, ...over, plugins: { updater: { ...baseConf.plugins.updater, ...over.plugins?.updater } } };
  const version = conf.version;
  const installer = join(targetDir, 'release/bundle/nsis', `${conf.productName}_${version}_x64-setup.exe`);
  const data = readFileSync(installer);
  const signature = readFileSync(`${installer}.sig`, 'utf8').trim();
  const pubkey = conf.plugins.updater.pubkey;
  if (!verifyMinisign(data, signature, pubkey)) throw new Error(`${installer}: signature does not match the update key in tauri.conf.json`);
  // Self-check: one changed byte must fail.
  const tampered = Buffer.from(data);
  tampered[tampered.length >> 1] ^= 1;
  if (verifyMinisign(tampered, signature, pubkey)) throw new Error('signature check is broken: a changed installer passed');
  const filesZip = join(dirname(installer), `${conf.productName}_${version}_x64-files.zip`);
  makeFilesZip(targetDir, filesZip, version);
  const filesSignature = readFileSync(`${filesZip}.sig`, 'utf8').trim();
  if (!verifyMinisign(readFileSync(filesZip), filesSignature, pubkey)) throw new Error(`${filesZip}: signature does not match the update key in tauri.conf.json`);

  const base = (opt('--base-url') ?? `https://github.com/Kasnak/kasnak-releases/releases/download/v${version}`).replace(/\/+$/, '');
  const feed = {
    version,
    ...(opt('--notes') ? { notes: opt('--notes') } : {}),
    pub_date: new Date().toISOString(),
    platforms: {
      'windows-x86_64': { signature, url: `${base}/${encodeURIComponent(basename(installer))}` },
      'windows-x86_64-files': { signature: filesSignature, url: `${base}/${encodeURIComponent(basename(filesZip))}` },
    },
  };
  // macOS and Linux (D-100): the Mac's app archive (release.sh packs it there; the key stays on this
  // PC) and the Linux bundles, signed here. The updater picks `<os>-<arch>-<bundle type>` first.
  const bundle = join(targetDir, 'release/bundle');
  const others = {
    'darwin-aarch64': join(bundle, 'macos', `${conf.productName}_${version}_aarch64.app.tar.gz`),
    'linux-x86_64-appimage': join(bundle, 'linux', `${conf.productName}_${version}_amd64.AppImage`),
    'linux-x86_64-deb': join(bundle, 'linux', `${conf.productName}_${version}_amd64.deb`),
  };
  for (const [platform, file] of Object.entries(others)) {
    if (!existsSync(file)) {
      console.warn(`no ${platform} update: ${file} is missing`);
      continue;
    }
    sign(file, version);
    const sig = readFileSync(`${file}.sig`, 'utf8').trim();
    if (!verifyMinisign(readFileSync(file), sig, pubkey)) throw new Error(`${file}: signature does not match the update key in tauri.conf.json`);
    feed.platforms[platform] = { signature: sig, url: `${base}/${encodeURIComponent(basename(file))}` };
  }
  const out = join(dirname(installer), 'latest.json');
  writeFileSync(out, `${JSON.stringify(feed, null, 2)}\n`);
  console.log(`signatures ok (${Object.keys(feed.platforms).join(', ')}); wrote ${filesZip} (+ .sig) and ${out}`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main(process.argv.slice(2));
