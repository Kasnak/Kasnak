// Write the update feed (`latest.json`, PLAN.md D-68) for a signed release build and check the
// installer's signature against the public key in tauri.conf.json before anything is published.
//
//   node apps/desktop/scripts/updater-feed.mjs <target dir> [--base-url <url>] [--notes <text>]
//
// <target dir> is the CARGO_TARGET_DIR of the release build (it holds release/bundle/nsis/). The
// installer is expected at <base-url>/<installer name>; the default base URL is the GitHub release
// of this version. Publish the installer and latest.json together (latest.json last).

import { createHash, createPublicKey, verify } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const conf = JSON.parse(readFileSync(resolve(dirname(fileURLToPath(import.meta.url)), '../src-tauri/tauri.conf.json'), 'utf8'));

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

function main(argv) {
  const opt = (name) => {
    const i = argv.indexOf(name);
    return i >= 0 ? argv[i + 1] : undefined;
  };
  const targetDir = argv[0];
  if (!targetDir || targetDir.startsWith('--')) throw new Error('usage: updater-feed.mjs <target dir> [--base-url <url>] [--notes <text>]');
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

  const base = (opt('--base-url') ?? `https://github.com/Kasnak/kasnak-releases/releases/download/v${version}`).replace(/\/+$/, '');
  const feed = {
    version,
    ...(opt('--notes') ? { notes: opt('--notes') } : {}),
    pub_date: new Date().toISOString(),
    platforms: { 'windows-x86_64': { signature, url: `${base}/${encodeURIComponent(basename(installer))}` } },
  };
  const out = join(dirname(installer), 'latest.json');
  writeFileSync(out, `${JSON.stringify(feed, null, 2)}\n`);
  console.log(`signature ok; wrote ${out}`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main(process.argv.slice(2));
