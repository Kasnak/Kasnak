// Kasnak's NSIS installer template: Tauri's own template with these changes.
// - Install modes (MA-02, windows/install-mode.nsh): "just for me" (default, no administrator
//   rights) or "for everyone on this PC" (Program Files, one UAC prompt); an installed Kasnak keeps
//   its mode. Built with installMode "currentUser"; for everyone the setup runs itself again as
//   administrator.
// - Maintenance (windows/maintenance.nsh): a setup run by hand over an installed Kasnak (any
//   version) shows one page, "Update / Repair / Uninstall" (or "install this older version anyway"),
//   with the installed folder read-only, then the progress page and the Finish page ("Run Kasnak").
//   No Welcome, License, users, folder or Tauri "uninstall first?" pages, and never an uninstall
//   first (PLAN.md D-70). A first install keeps every page (Welcome, License, users, folder,
//   progress, Finish). Passive runs (the in-app updater's /P /UPDATE /R, D-68) and silent ones
//   stay as Tauri makes them: no pages, and /R opens Kasnak again. A running Kasnak is still only
//   closed after the user agrees (unsaved work).
//
// The template is taken from the Tauri CLI that builds the bundle (it is embedded in the CLI
// binary as plain text), so it always matches that CLI; every change below must find its anchor
// exactly once, or the build stops. Run by build-native.mjs before makensis; the output is
// src-tauri/windows/installer.nsi (bundle.windows.nsis.template, not committed).
// Tauri's template: Apache-2.0 OR MIT, (c) Tauri Programme within The Commons Conservancy.

import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const appDir = resolve(here, '..');
const installModeNsh = join(appDir, 'src-tauri', 'windows', 'install-mode.nsh');
const maintenanceNsh = join(appDir, 'src-tauri', 'windows', 'maintenance.nsh');

/** The installer.nsi embedded in the Tauri CLI binary used by this app. */
export function tauriTemplate() {
  const require = createRequire(join(appDir, 'package.json'));
  const cliDir = dirname(require.resolve('@tauri-apps/cli/package.json'));
  const nativePkg = `@tauri-apps/cli-${process.platform}-${process.arch}${process.platform === 'win32' ? '-msvc' : ''}`;
  const nativeDir = dirname(createRequire(join(cliDir, 'package.json')).resolve(`${nativePkg}/package.json`));
  const { main } = JSON.parse(readFileSync(join(nativeDir, 'package.json'), 'utf8'));
  const bin = readFileSync(join(nativeDir, main ?? `cli.${process.platform}-${process.arch}.node`)).toString('latin1');
  const start = bin.search(/Unicode true\r?\nManifestDPIAware true\r?\n/);
  const endMarker = bin.indexOf('FileAssociation.nsh; from https://', start);
  if (start < 0 || endMarker < 0) throw new Error('[nsis-template] Tauri installer template not found in the CLI binary');
  // The binary was read as latin1; the template itself is UTF-8 text (CRLF in the binary).
  const text = Buffer.from(bin.slice(start, endMarker), 'latin1').toString('utf8').replace(/\r\n/g, '\n');
  return text.slice(0, text.lastIndexOf('FunctionEnd\n') + 'FunctionEnd\n'.length);
}

const PATCHES = [
  // Our variable, next to Tauri's mode variables.
  ['Var PassiveMode\n', 'Var PassiveMode\nVar KasnakUpdate ; run by hand over an installed Kasnak: the maintenance page\n'],
  // Install modes and the maintenance page: the functions and strings (after the languages,
  // before .onInit) ...
  [
    '!insertmacro MUI_RESERVEFILE_LANGDLL\n',
    `!insertmacro MUI_RESERVEFILE_LANGDLL\n!include "${installModeNsh}"\n!include "${maintenanceNsh}"\n`,
  ],
  // ... the mode, context and folder, before Tauri's default folder (which it then skips) ...
  [
    '  !insertmacro SetContext\n\n  ${If} $INSTDIR == "${PLACEHOLDER_INSTALL_DIR}"\n',
    '  !insertmacro SetContext\n  Call KasnakInitMode\n\n  ${If} $INSTDIR == "${PLACEHOLDER_INSTALL_DIR}"\n',
  ],
  // ... the "Choose Users" page after Welcome and License, then the maintenance page ...
  [
    '; 4. Custom page to ask user if he wants to reinstall/uninstall\n',
    '; 3b. Kasnak: install just for me or for everyone\nPage custom KasnakModePage KasnakModePageLeave\n\n' +
      '; 3c. Kasnak: update, repair or uninstall an installed Kasnak\nPage custom KasnakMaintenancePage KasnakMaintenanceLeave\n\n' +
      '; 4. Custom page to ask user if he wants to reinstall/uninstall\n',
  ],
  // ... which the setup run again as administrator does not show again ...
  [
    '!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive\n!insertmacro MUI_PAGE_WELCOME\n',
    '!define MUI_PAGE_CUSTOMFUNCTION_PRE KasnakSkipIntro\n!insertmacro MUI_PAGE_WELCOME\n',
  ],
  [
    '  !define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive\n  !insertmacro MUI_PAGE_LICENSE',
    '  !define MUI_PAGE_CUSTOMFUNCTION_PRE KasnakSkipIntro\n  !insertmacro MUI_PAGE_LICENSE',
  ],
  // ... the uninstaller finds its own mode (and asks for administrator rights for everyone) ...
  ['  !insertmacro MUI_UNGETLANGUAGE\n', '  !insertmacro MUI_UNGETLANGUAGE\n  Call un.KasnakInitMode\n'],
  // ... and removes its uninstall entry from HKCU or HKLM (Tauri's currentUser mode: HKCU only).
  ['    DeleteRegKey HKCU "${UNINSTKEY}"\n', '    DeleteRegKey SHCTX "${UNINSTKEY}"\n'],
  // The folder and start menu pages Tauri skips in passive mode are skipped after the maintenance
  // page too (an update stays in Kasnak's folder; Welcome and License: KasnakSkipIntro).
  [
    'Function SkipIfPassive\n  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}\nFunctionEnd\n',
    'Function SkipIfPassive\n  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}\n  ${IfThen} $KasnakUpdate = 1  ${|} Abort ${|}\nFunctionEnd\n',
  ],
  // Tauri's "uninstall before installing?" page: the maintenance page has decided (in place).
  [
    'Function PageReinstall\n',
    'Function PageReinstall\n  ${IfThen} $KasnakUpdate = 1 ${|} Abort ${|} ; Kasnak: the maintenance page decided\n',
  ],
  // The Finish page ("Run Kasnak", checked by default) after an update or repair too, without the
  // desktop shortcut box in update mode; never in passive mode.
  [
    '!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive\n!insertmacro MUI_PAGE_FINISH\n',
    '!define MUI_PAGE_CUSTOMFUNCTION_PRE KasnakFinishPre\n!define MUI_PAGE_CUSTOMFUNCTION_SHOW KasnakFinishShow\n!insertmacro MUI_PAGE_FINISH\n',
  ],
  // Detect the installed Kasnak once the install context (HKCU or HKLM, from KasnakInitMode) and
  // its folder are known: a run by hand (not passive, not silent) shows the maintenance page.
  [
    '  !if "${INSTALLMODE}" == "both"\n    !insertmacro MULTIUSER_INIT\n  !endif\n',
    `  !if "\${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_INIT
  !endif

  ; Kasnak: run by hand over an installed Kasnak (any version), the maintenance page asks
  ; (update, repair or uninstall; never an uninstall first, PLAN.md D-70).
  \${If} $PassiveMode <> 1
  \${AndIfNot} \${Silent}
    ReadRegStr $R0 SHCTX "\${UNINSTKEY}" "DisplayVersion"
    ReadRegStr $R1 SHCTX "\${UNINSTKEY}" "UninstallString"
    \${If} $R0 != ""
    \${AndIf} $R1 != ""
      StrCpy $KasnakUpdate 1
    \${EndIf}
  \${EndIf}
`,
  ],
];

/** Tauri's template with Kasnak's changes; throws when an anchor is not found exactly once. */
export function kasnakTemplate(source = tauriTemplate()) {
  let out = source;
  for (const [anchor, replacement] of PATCHES) {
    const first = out.indexOf(anchor);
    if (first < 0 || out.indexOf(anchor, first + 1) >= 0) {
      throw new Error(`[nsis-template] Tauri's installer template changed: anchor not found exactly once:\n${anchor}`);
    }
    out = out.slice(0, first) + replacement + out.slice(first + anchor.length);
  }
  return out;
}

/** Write src-tauri/windows/installer.nsi. */
export function writeInstallerTemplate() {
  const out = join(appDir, 'src-tauri', 'windows', 'installer.nsi');
  writeFileSync(out, kasnakTemplate());
  console.log(`[nsis-template] ${out}`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) writeInstallerTemplate();
