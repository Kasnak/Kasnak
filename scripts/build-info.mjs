// Build stamp for the apps (PLAN.md D-65): product version, short git commit and build time.
// Used by the Vite configs of apps/desktop and apps/web as the `__KASNAK_BUILD__` constant;
// the app shows it in Help ▸ About and Settings so installed builds can be told apart.

import { execSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

function git(args, cwd) {
  return execSync(`git ${args}`, { cwd, stdio: ['ignore', 'pipe', 'ignore'] }).toString().trim();
}

/** `{ version, commit, built }` for the app whose package.json is at `packageJson` (path or file URL). */
export function buildInfo(packageJson) {
  const { version } = JSON.parse(readFileSync(packageJson, 'utf8'));
  let commit = 'dev';
  try {
    commit = git('rev-parse --short HEAD');
    // "+" = built from a working tree with uncommitted changes.
    if (git('status --porcelain --untracked-files=no')) commit += '+';
  } catch {
    // Not a git checkout (source tarball): keep "dev".
  }
  return { version, commit, built: new Date().toISOString() };
}
