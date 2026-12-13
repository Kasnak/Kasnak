; Kasnak NSIS installer hooks (included by Tauri's installer template through
; bundle.windows.nsis.installerHooks in tauri.windows.conf.json).
;
; Installs, for the user or for everyone on the computer (the install mode, install-mode.nsh), and
; removes again on uninstall:
; - the .kas thumbnail provider (PLAN.md D-35, apps/desktop/shell/windows), registered below;
; - kasnak-mcp.exe, the MCP stdio bridge / headless server (D-32), next to the app.
; Both are built and copied next to this file / into ..\sidecar by scripts/build-native.mjs
; (run from beforeBuildCommand) before makensis runs.
;
; Registry (SHCTX = HKCU for a just-for-me install, HKLM for one for everyone):
;   Software\Classes\CLSID\{CLSID}                    "Kasnak thumbnail provider", DisableProcessIsolation=1
;   Software\Classes\CLSID\{CLSID}\InprocServer32     "$INSTDIR\kasnak_thumbnail.dll", ThreadingModel=Apartment
;   Software\Classes\.kas\ShellEx\{e357fccd-...}      "{CLSID}"  (IThumbnailProvider handler)
;   Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved  {CLSID}
; DisableProcessIsolation: Windows' isolated thumbnail host does not see per-user COM classes
; (REGDB_E_CLASSNOTREG), so the per-user provider has to run in Explorer's process; also set for
; an install for everyone, where the provider was tested in-process.

!include LogicLib.nsh

!define KASNAK_HOOKS_DIR "${__FILEDIR__}"
!define KASNAK_THUMB_CLSID "{69776793-D121-46A7-9166-D55BDB438262}"
!define KASNAK_THUMB_HANDLER "{e357fccd-a995-4576-b01f-234630154e96}"
!define KASNAK_THUMB_DLL "kasnak_thumbnail.dll"
!define KASNAK_THUMB_NAME "Kasnak thumbnail provider"
!define KASNAK_MCP_EXE "kasnak-mcp.exe"
!define KASNAK_APPROVED "Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved"

; SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, NULL, NULL): Explorer reloads associations.
!macro KASNAK_NOTIFY_SHELL
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

; Remove an installed file that may be in use (Explorer holds the DLL, an AI app may be running
; the MCP bridge). An in-use file cannot be deleted or overwritten, but it can be renamed, so it
; is moved to a temporary name and deleted later.
!macro KASNAK_REMOVE_IN_USE FILE
  ${If} ${FileExists} "$INSTDIR\${FILE}"
    Delete "$INSTDIR\${FILE}"
    ${If} ${FileExists} "$INSTDIR\${FILE}"
      Push $R9
      GetTempFileName $R9
      Delete $R9
      Rename "$INSTDIR\${FILE}" $R9
      Delete /REBOOTOK $R9
      Pop $R9
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro KASNAK_REMOVE_IN_USE "${KASNAK_THUMB_DLL}"
  !insertmacro KASNAK_REMOVE_IN_USE "${KASNAK_MCP_EXE}"
  SetOutPath "$INSTDIR"
  File "/oname=${KASNAK_THUMB_DLL}" "${KASNAK_HOOKS_DIR}\${KASNAK_THUMB_DLL}"
  File "/oname=${KASNAK_MCP_EXE}" "${KASNAK_HOOKS_DIR}\..\sidecar\${KASNAK_MCP_EXE}"
  WriteRegStr SHCTX "Software\Classes\CLSID\${KASNAK_THUMB_CLSID}" "" "${KASNAK_THUMB_NAME}"
  WriteRegDWORD SHCTX "Software\Classes\CLSID\${KASNAK_THUMB_CLSID}" "DisableProcessIsolation" 1
  WriteRegStr SHCTX "Software\Classes\CLSID\${KASNAK_THUMB_CLSID}\InprocServer32" "" "$INSTDIR\${KASNAK_THUMB_DLL}"
  WriteRegStr SHCTX "Software\Classes\CLSID\${KASNAK_THUMB_CLSID}\InprocServer32" "ThreadingModel" "Apartment"
  WriteRegStr SHCTX "Software\Classes\.kas\ShellEx\${KASNAK_THUMB_HANDLER}" "" "${KASNAK_THUMB_CLSID}"
  WriteRegStr SHCTX "${KASNAK_APPROVED}" "${KASNAK_THUMB_CLSID}" "${KASNAK_THUMB_NAME}"
  !insertmacro KASNAK_NOTIFY_SHELL
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DeleteRegKey SHCTX "Software\Classes\.kas\ShellEx\${KASNAK_THUMB_HANDLER}"
  DeleteRegKey /ifempty SHCTX "Software\Classes\.kas\ShellEx"
  DeleteRegKey SHCTX "Software\Classes\CLSID\${KASNAK_THUMB_CLSID}"
  DeleteRegValue SHCTX "${KASNAK_APPROVED}" "${KASNAK_THUMB_CLSID}"
  !insertmacro KASNAK_NOTIFY_SHELL
  !insertmacro KASNAK_REMOVE_IN_USE "${KASNAK_THUMB_DLL}"
  !insertmacro KASNAK_REMOVE_IN_USE "${KASNAK_MCP_EXE}"
  ; old program files an in-app update could not delete yet (D-68, src-tauri/src/file_update.rs)
  Delete /REBOOTOK "$INSTDIR\*.old"
!macroend

; Tauri's unassociate writes back the .kas class it saved when associating: empty after a first
; install, Kasnak's own (now deleted) class after any install over an installed Kasnak (update,
; repair). An empty HKCU .kas left by a just-for-me install would hide the association of a later
; install for everyone, so the key goes when its class is one of these and nothing is under it
; (/ifempty would keep it: it has values).
!macro NSIS_HOOK_POSTUNINSTALL
  ReadRegStr $R0 SHCTX "Software\Classes\.kas" ""
  ${If} $R0 == ""
  ${OrIf} $R0 == "${PRODUCTNAME} design" ; the class name in tauri.conf.json's fileAssociations
    DeleteRegKey /ifnosubkeys SHCTX "Software\Classes\.kas"
  ${EndIf}
!macroend
