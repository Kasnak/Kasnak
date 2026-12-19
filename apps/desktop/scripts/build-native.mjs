// Build the native pieces that ship inside the desktop bundle. Run by Tauri's
// beforeBuildCommand (platform configs) from apps/desktop, before the app itself is compiled.
//
// - every platform: the `kasnak-mcp` stdio bridge / headless MCP server (PLAN.md D-32),
//   release build, copied to src-tauri/sidecar/ (bundled next to the app executable);
// - Windows: the .kas thumbnail provider DLL (D-35) → src-tauri/windows/kasnak_thumbnail.dll, and
//   the installer template that updates an installed Kasnak in place (D-70, nsis-template.mjs);
// - macOS: the Quick Look thumbnail extension (shell/macos/build.sh);
// - Linux: the `kasnak` CLI, whose `kasnak thumbnail` is the freedesktop thumbnailer (D-35).
//
// The caller's CARGO_TARGET_DIR is respected; TAURI_ENV_TARGET_TRIPLE (set by the Tauri CLI)
// selects the target when cross-building.

import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { writeInstallerTemplate } from './nsis-template.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const appDir = resolve(here, '..');
const repoRoot = resolve(appDir, '../..');
const cargo = process.env.CARGO ?? 'cargo';
const target = process.env.TAURI_ENV_TARGET_TRIPLE;
const isWindows = target ? target.includes('windows') : process.platform === 'win32';
const isMac = target ? target.includes('apple') : process.platform === 'darwin';
const isLinux = target ? target.includes('linux') : process.platform === 'linux';

function cargoBuild(pkg) {
  const args = ['build', '--release', '-p', pkg];
  if (target && target !== 'universal-apple-darwin') args.push('--target', target);
  execFileSync(cargo, args, { cwd: repoRoot, stdio: 'inherit' });
}

function releaseDir() {
  const metadata = JSON.parse(
    execFileSync(cargo, ['metadata', '--format-version', '1', '--no-deps'], {
      cwd: repoRoot,
      maxBuffer: 64 * 1024 * 1024,
    }).toString(),
  );
  const base = metadata.target_directory;
  return target && target !== 'universal-apple-darwin' ? join(base, target, 'release') : join(base, 'release');
}

function copyInto(file, outDir) {
  if (!existsSync(file)) throw new Error(`[build-native] ${file} was not produced`);
  mkdirSync(outDir, { recursive: true });
  const dest = join(outDir, file.split(/[\\/]/).pop());
  copyFileSync(file, dest);
  console.log(`[build-native] ${file} -> ${dest}`);
  return dest;
}

const exe = isWindows ? '.exe' : '';
cargoBuild('kasnak-mcp');
if (isWindows) cargoBuild('kasnak-thumbnail-windows');
if (isLinux) cargoBuild('kasnak-cli');
const out = releaseDir();
const mcp = copyInto(join(out, `kasnak-mcp${exe}`), join(appDir, 'src-tauri', 'sidecar'));
// macOS: Apple notarizes only executables signed with a Developer ID, a secure timestamp and the
// hardened runtime. Tauri signs the app and its main program but not this helper, so sign it here
// with the identity Tauri uses (APPLE_SIGNING_IDENTITY); without one it stays as the linker left it.
if (isMac && process.env.APPLE_SIGNING_IDENTITY) {
  execFileSync('codesign', ['--force', '--options', 'runtime', '--timestamp', '--sign', process.env.APPLE_SIGNING_IDENTITY, mcp], {
    stdio: 'inherit',
  });
}
if (isLinux) copyInto(join(out, 'kasnak'), join(appDir, 'src-tauri', 'sidecar'));
if (isWindows) copyInto(join(out, 'kasnak_thumbnail.dll'), join(appDir, 'src-tauri', 'windows'));
if (isWindows) writeInstallerTemplate();
if (isMac) execFileSync('sh', [join(appDir, 'shell', 'macos', 'build.sh')], { stdio: 'inherit' });
