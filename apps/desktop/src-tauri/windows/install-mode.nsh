; Kasnak's install modes (tools catalogue MA-02): "just for me" (the default: the user's own
; Programs folder and HKCU, no administrator rights, no UAC prompt) or "for everyone on this PC"
; (Program Files and HKLM, one UAC prompt). Included into Tauri's NSIS template by
; scripts/nsis-template.mjs, which also adds the calls to it. The bundle is built with
; installMode "currentUser" (RequestExecutionLevel user); for everyone, the setup runs itself
; again as administrator with /AllUsers. (Tauri's own "both" mode needs administrator rights
; even for a per-user install.)
;
; The mode, first match wins:
; 1. /AllUsers or /CurrentUser on the command line;
; 2. an installed Kasnak keeps its mode (the user's own install first, then one for everyone), so
;    an update, by hand or from the app (/P /UPDATE /R), never asks and never makes a second copy;
; 3. otherwise the "Choose Users" page (default: just me). Silent and passive first installs are
;    just for me.

Var KasnakAllUsers ; 1 = for everyone, 0 = just me, "" = not decided (the page asks)
Var KasnakJustMeRadio

!ifdef LANG_ENGLISH
  LangString kasnakModeTitle ${LANG_ENGLISH} "Choose Users"
  LangString kasnakModeSubtitle ${LANG_ENGLISH} "Choose who can use ${PRODUCTNAME} on this PC."
  LangString kasnakModeText ${LANG_ENGLISH} "Install ${PRODUCTNAME} for your own Windows account only, or for every account on this PC. Updates keep this choice."
  LangString kasnakModeJustMe ${LANG_ENGLISH} "Just for me (no administrator rights needed)"
  LangString kasnakModeEveryone ${LANG_ENGLISH} "For everyone on this PC (needs administrator rights)"
  LangString kasnakNeedsAdmin ${LANG_ENGLISH} "${PRODUCTNAME} is installed for everyone on this PC: installing or removing it needs administrator rights."
!endif
!ifdef LANG_TURKISH
  LangString kasnakModeTitle ${LANG_TURKISH} "Kullanıcı seçimi"
  LangString kasnakModeSubtitle ${LANG_TURKISH} "${PRODUCTNAME} uygulamasını bu bilgisayarda kimlerin kullanacağını seçin."
  LangString kasnakModeText ${LANG_TURKISH} "${PRODUCTNAME} yalnızca kendi Windows hesabınıza ya da bu bilgisayardaki tüm hesaplara kurulabilir. Güncellemeler bu seçimi korur."
  LangString kasnakModeJustMe ${LANG_TURKISH} "Yalnızca benim için (yönetici izni gerekmez)"
  LangString kasnakModeEveryone ${LANG_TURKISH} "Bu bilgisayardaki herkes için (yönetici izni gerekir)"
  LangString kasnakNeedsAdmin ${LANG_TURKISH} "${PRODUCTNAME} bu bilgisayardaki herkes için kurulu: kurmak veya kaldırmak yönetici izni gerektirir."
!endif

; $R0 = 1 when ROOT has an installed ${PRODUCTNAME} whose uninstaller is still on disk (a leftover
; key, such as an old install folder under Software\${MANUFACTURER}, does not count).
!macro KasnakInstalledIn ROOT
  ReadRegStr $R0 ${ROOT} "${UNINSTKEY}" "UninstallString"
  StrCpy $R0 $R0 -1 1 ; drop the quotes
  ${If} $R0 != ""
  ${AndIf} ${FileExists} "$R0"
    StrCpy $R0 1
  ${Else}
    StrCpy $R0 0
  ${EndIf}
!macroend

; .onInit, after Tauri's SetContext: choose the mode, the shell/registry context and the folder.
Function KasnakInitMode
  StrCpy $KasnakAllUsers ""
  ${GetOptions} $CMDLINE "/CurrentUser" $R0
  ${IfNot} ${Errors}
    StrCpy $KasnakAllUsers 0
  ${EndIf}
  ${GetOptions} $CMDLINE "/AllUsers" $R0
  ${IfNot} ${Errors}
    StrCpy $KasnakAllUsers 1
  ${EndIf}
  ${If} $KasnakAllUsers == ""
    !insertmacro KasnakInstalledIn HKCU
    ${If} $R0 = 1
      StrCpy $KasnakAllUsers 0
    ${Else}
      !insertmacro KasnakInstalledIn HKLM
      ${IfThen} $R0 = 1 ${|} StrCpy $KasnakAllUsers 1 ${|}
    ${EndIf}
  ${EndIf}

  ${If} $KasnakAllUsers = 1
    UserInfo::GetAccountType
    Pop $R0
    ${If} $R0 != "Admin"
      ; /AllUsers was given (or this is the setup run as administrator) and there are still no
      ; rights: stop rather than ask again.
      ${GetOptions} $CMDLINE "/AllUsers" $R0
      ${IfNot} ${Errors}
        MessageBox MB_ICONSTOP "$(kasnakNeedsAdmin)" /SD IDOK
        SetErrorLevel 740 ; ERROR_ELEVATION_REQUIRED
        Quit
      ${EndIf}
      Call KasnakRunAsAdmin
      Quit ; the UAC prompt was declined
    ${EndIf}
    SetShellVarContext all
  ${EndIf}

  ; No /D= on the command line: the mode's folder, or the installed Kasnak's own.
  ${If} $INSTDIR == "${PLACEHOLDER_INSTALL_DIR}"
    ${If} $KasnakAllUsers = 1
      StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCTNAME}"
    ${Else}
      GetKnownFolderPath $INSTDIR {5CD7AEE2-2219-4A67-B85D-6C9CE15660CB} ; FOLDERID_UserProgramFiles
      ${IfThen} $INSTDIR == "" ${|} StrCpy $INSTDIR "$LOCALAPPDATA\Programs" ${|}
      StrCpy $INSTDIR "$INSTDIR\${PRODUCTNAME}"
    ${EndIf}
    !insertmacro KasnakInstalledIn SHCTX
    ${IfThen} $R0 = 1 ${|} Call RestorePreviousInstallLocation ${|}
  ${EndIf}
FunctionEnd

; Run this setup again as administrator for everyone (/AllUsers before the same arguments: one UAC
; prompt) and quit when it is done. Returns only when the UAC prompt was declined.
Function KasnakRunAsAdmin
  ${GetParameters} $R0
  HideWindow
  ClearErrors
  ExecShellWait "runas" "$EXEPATH" "/AllUsers $R0"
  ${IfNot} ${Errors}
    Quit
  ${EndIf}
  BringToFront
FunctionEnd

; The "Choose Users" page, only when nothing decided the mode.
Function KasnakModePage
  ${If} $PassiveMode = 1
  ${OrIf} $KasnakAllUsers != ""
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "$(kasnakModeTitle)" "$(kasnakModeSubtitle)"
  nsDialogs::Create 1018
  Pop $R0
  ${IfThen} $(^RTL) = 1 ${|} nsDialogs::SetRTL $(^RTL) ${|}
  ${NSD_CreateLabel} 0 0 100% 36u "$(kasnakModeText)"
  Pop $R0
  ${NSD_CreateRadioButton} 30u 50u -30u 10u "$(kasnakModeJustMe)"
  Pop $KasnakJustMeRadio
  ${NSD_CreateRadioButton} 30u 70u -30u 10u "$(kasnakModeEveryone)"
  Pop $R0
  ${NSD_Check} $KasnakJustMeRadio
  ${NSD_SetFocus} $KasnakJustMeRadio
  nsDialogs::Show
FunctionEnd
Function KasnakModePageLeave
  ${NSD_GetState} $KasnakJustMeRadio $R0
  ${If} $R0 <> ${BST_CHECKED}
    Call KasnakRunAsAdmin
    Abort ; UAC declined: stay on this page
  ${EndIf}
FunctionEnd

; Welcome and License: skipped in passive mode, over an installed Kasnak (the maintenance page comes
; first) and by the setup run again as administrator (the user has seen them).
Function KasnakSkipIntro
  ${If} $PassiveMode = 1
  ${OrIf} $KasnakUpdate = 1
    Abort
  ${EndIf}
  ${GetOptions} $CMDLINE "/AllUsers" $R0
  ${IfNot} ${Errors}
    Abort
  ${EndIf}
FunctionEnd

; un.onInit: the uninstaller of an install for everyone (the HKLM entry points here) works in the
; all-users context and runs itself again as administrator (one UAC prompt).
Function un.KasnakInitMode
  ReadRegStr $R0 HKLM "${UNINSTKEY}" "UninstallString"
  ${If} $R0 != "$\"$INSTDIR\uninstall.exe$\""
    Return
  ${EndIf}
  SetShellVarContext all
  UserInfo::GetAccountType
  Pop $R0
  ${If} $R0 != "Admin"
    ${GetOptions} $CMDLINE "/AllUsers" $R0
    ${IfNot} ${Errors}
      MessageBox MB_ICONSTOP "$(kasnakNeedsAdmin)" /SD IDOK
      SetErrorLevel 740 ; ERROR_ELEVATION_REQUIRED
      Quit
    ${EndIf}
    ${GetParameters} $R0
    ExecShellWait "runas" "$INSTDIR\uninstall.exe" "/AllUsers $R0"
    Quit
  ${EndIf}
FunctionEnd
