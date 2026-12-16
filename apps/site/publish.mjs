#!/usr/bin/env node
// Publishes the website: builds it and puts the result on the branch GitHub Pages serves at https://kasnak.org.
//
//   node apps/site/publish.mjs          build only (apps/site/dist)
//   node apps/site/publish.mjs --push   build and publish
//
// `website-live` holds only the built files and is replaced by one new commit each time; the history is in the source.
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const DOMAIN = 'kasnak.org';
const BRANCH = 'website-live';
const root = fileURLToPath(new URL('../../', import.meta.url));
const dist = join(root, 'apps/site/dist');
const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim();
const push = process.argv.includes('--push');

// what is public must match a commit that anyone can look up
if (push && git('status', '--porcelain')) { console.error('Commit your changes first: only committed code is published.'); process.exit(1); }
if (!existsSync(join(root, 'packages/engine-wasm/pkg/kasnak_wasm_bg.wasm'))) { console.error('Build the engine first: pnpm --filter @kasnak/engine-wasm build:wasm'); process.exit(1); }
execFileSync('pnpm', ['--filter', '@kasnak/site', 'build'], { cwd: root, stdio: 'inherit', shell: true });
if (!push) { console.log(`Built ${dist}. Add --push to publish it.`); process.exit(0); }

const out = mkdtempSync(join(tmpdir(), 'kasnak-site-'));
const inOut = (...args) => execFileSync('git', ['-c', 'core.autocrlf=false', '-c', `user.name=${git('config', 'user.name')}`, '-c', `user.email=${git('config', 'user.email')}`, ...args], { cwd: out, stdio: 'inherit' });
cpSync(dist, out, { recursive: true });
writeFileSync(join(out, 'CNAME'), `${DOMAIN}\n`); // keeps the address: Pages reads it from the published branch
writeFileSync(join(out, '.nojekyll'), ''); // serve the files as they are
inOut('init', '-q', '-b', BRANCH);
inOut('add', '-A');
inOut('commit', '-q', '-m', `Website built from ${git('rev-parse', '--short', 'HEAD')}`);
inOut('push', '--force', git('remote', 'get-url', 'origin'), BRANCH);
console.log(`Published to ${BRANCH}. https://${DOMAIN} updates in a few minutes.`);
