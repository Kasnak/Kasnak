// Kasnak's NSIS installer template: Tauri's own template with two changes.
// - Install modes (MA-02, windows/install-mode.nsh): "just for me" (default, no administrator
//   rights) or "for everyone on this PC" (Program Files, one UAC prompt); an installed Kasnak keeps
//   its mode. Built with installMode "currentUser"; for everyone the setup runs itself again as
//   administrator.
// - PLAN.md D-70: running the installer of the same or a newer Kasnak over an installed one is an
//   update in place, the way the in-app updater (D-68) installs: no Welcome, License, "uninstall
//   first", folder or finish pages and no uninstall; one progress bar, then Kasnak opens again. A
//   first install keeps every page; a running Kasnak is still only closed after the user agrees
//   (unsaved work).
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
  ['Var PassiveMode\n', 'Var PassiveMode\nVar KasnakUpdate ; D-70: installing over an installed Kasnak\n'],
  // Install modes: the functions and strings (after the languages, before .onInit) ...
  ['!insertmacro MUI_RESERVEFILE_LANGDLL\n', `!insertmacro MUI_RESERVEFILE_LANGDLL\n!include "${installModeNsh}"\n`],
  // ... the mode, context and folder, before Tauri's default folder (which it then skips) ...
  [
    '  !insertmacro SetContext\n\n  ${If} $INSTDIR == "${PLACEHOLDER_INSTALL_DIR}"\n',
    '  !insertmacro SetContext\n  Call KasnakInitMode\n\n  ${If} $INSTDIR == "${PLACEHOLDER_INSTALL_DIR}"\n',
  ],
  // ... the "Choose Users" page after Welcome and License ...
  [
    '; 4. Custom page to ask user if he wants to reinstall/uninstall\n',
    '; 3b. Kasnak: install just for me or for everyone\nPage custom KasnakModePage KasnakModePageLeave\n\n; 4. Custom page to ask user if he wants to reinstall/uninstall\n',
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
  // Every page Tauri skips in passive mode is skipped for an update too (Welcome, License,
  // folder, start menu, finish).
  [
    'Function SkipIfPassive\n  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}\nFunctionEnd\n',
    'Function SkipIfPassive\n  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}\n  ${IfThen} $KasnakUpdate = 1  ${|} Abort ${|}\nFunctionEnd\n',
  ],
  // The "uninstall before installing?" page: answered as in update mode (keep, install over it).
  ['  ${If} $PassiveMode = 1\n    Call PageLeaveReinstall\n', '  ${If} $PassiveMode = 1\n  ${OrIf} $KasnakUpdate = 1\n    Call PageLeaveReinstall\n'],
  // Close the progress page by itself.
  [
    '  ; Auto close this page for passive mode\n  ${If} $PassiveMode = 1\n',
    '  ; Auto close this page for passive mode\n  ${If} $PassiveMode = 1\n  ${OrIf} $KasnakUpdate = 1\n',
  ],
  // Open Kasnak again (the finish page with its "Run" box is skipped).
  [
    'Function .onInstSuccess\n',
    'Function .onInstSuccess\n  ${If} $KasnakUpdate = 1\n    nsis_tauri_utils::RunAsUser "$INSTDIR\\${MAINBINARYNAME}.exe" ""\n  ${EndIf}\n',
  ],
  // Detect the update once the install context (HKCU or HKLM, from KasnakInitMode) and the
  // previous folder are known. Same or newer version over an installed one = update; a downgrade
  // keeps Tauri's pages.
  [
    '  !if "${INSTALLMODE}" == "both"\n    !insertmacro MULTIUSER_INIT\n  !endif\n',
    `  !if "\${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_INIT
  !endif

  ; Kasnak (PLAN.md D-70): over an installed Kasnak of the same or an older version, update in place.
  \${If} $PassiveMode <> 1
  \${AndIfNot} \${Silent}
    ReadRegStr $R0 SHCTX "\${UNINSTKEY}" "DisplayVersion"
    ReadRegStr $R1 SHCTX "\${UNINSTKEY}" "UninstallString"
    \${If} $R0 != ""
    \${AndIf} $R1 != ""
      nsis_tauri_utils::SemverCompare "\${VERSION}" $R0
      Pop $R0
      \${If} $R0 >= 0
        StrCpy $KasnakUpdate 1
        StrCpy $UpdateMode 1
      \${EndIf}
    \${EndIf}
  \${EndIf}
`,
  ],
];

/** Tauri's template with Kasnak's update-in-place change; throws when an anchor is not found exactly once. */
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
