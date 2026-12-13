; Kasnak's maintenance page: a setup run by hand while Kasnak is installed (any version, either
; install mode) asks what to do instead of showing the first-install pages:
; - Update to this version (the default when this setup is newer): in place, settings, designs
;   and shortcuts kept, no uninstall first (PLAN.md D-70);
; - Repair (the default for the same version, also offered when this setup is newer): this
;   version's files again, in place, and the shortcuts put back;
; - Uninstall: the installed uninstaller, then this setup closes;
; - an installed Kasnak newer than this setup: "install this older version anyway" or Uninstall,
;   nothing chosen (Cancel is the default).
; The folder is shown, not asked: an update stays where Kasnak is. The progress page and the Finish
; page ("Run Kasnak", checked) follow. Included by scripts/nsis-template.mjs, which adds the page
; and sets $KasnakUpdate in .onInit. Passive (/P: the in-app updater's /P /UPDATE /R) and silent
; (/S) runs never show it. When the installer offers a new language, add the strings here.

Var KasnakOldVersion ; the installed version
Var KasnakRepairRadio
Var KasnakUninstallRadio

!ifdef LANG_ENGLISH
  LangString kasnakMaintTitle ${LANG_ENGLISH} "${PRODUCTNAME} is already installed"
  LangString kasnakMaintSubtitle ${LANG_ENGLISH} "Choose what to do."
  LangString kasnakMaintText ${LANG_ENGLISH} "${PRODUCTNAME} $KasnakOldVersion is installed in the folder below. What would you like to do?"
  LangString kasnakMaintNewer ${LANG_ENGLISH} "${PRODUCTNAME} $KasnakOldVersion is installed in the folder below. It is newer than this setup (${VERSION}). What would you like to do?"
  LangString kasnakMaintUpdate ${LANG_ENGLISH} "Update to ${VERSION}"
  LangString kasnakMaintRepair ${LANG_ENGLISH} "Repair: install ${VERSION} again and restore its shortcuts"
  LangString kasnakMaintOlder ${LANG_ENGLISH} "Install this older version (${VERSION}) anyway"
  LangString kasnakMaintUninstall ${LANG_ENGLISH} "Uninstall ${PRODUCTNAME}"
  LangString kasnakMaintFolder ${LANG_ENGLISH} "Updates and repairs stay in this folder and keep your settings and designs. To move ${PRODUCTNAME}, uninstall it first, then install it again."
!endif
!ifdef LANG_TURKISH
  LangString kasnakMaintTitle ${LANG_TURKISH} "${PRODUCTNAME} zaten kurulu"
  LangString kasnakMaintSubtitle ${LANG_TURKISH} "Ne yapmak istediğinizi seçin."
  LangString kasnakMaintText ${LANG_TURKISH} "${PRODUCTNAME} $KasnakOldVersion aşağıdaki klasörde kurulu. Ne yapmak istersiniz?"
  LangString kasnakMaintNewer ${LANG_TURKISH} "${PRODUCTNAME} $KasnakOldVersion aşağıdaki klasörde kurulu ve bu kurulum dosyasından (${VERSION}) daha yeni. Ne yapmak istersiniz?"
  LangString kasnakMaintUpdate ${LANG_TURKISH} "${VERSION} sürümüne güncelle"
  LangString kasnakMaintRepair ${LANG_TURKISH} "Onar: ${VERSION} sürümünü yeniden kur, kısayollarını geri getir"
  LangString kasnakMaintOlder ${LANG_TURKISH} "Yine de bu eski sürümü (${VERSION}) kur"
  LangString kasnakMaintUninstall ${LANG_TURKISH} "${PRODUCTNAME} uygulamasını kaldır"
  LangString kasnakMaintFolder ${LANG_TURKISH} "Güncelleme ve onarım bu klasörde yapılır; ayarlarınız ve tasarımlarınız korunur. ${PRODUCTNAME} uygulamasını başka bir yere taşımak için önce kaldırın, sonra yeniden kurun."
!endif

Function KasnakMaintenancePage
  ${IfThen} $KasnakUpdate <> 1 ${|} Abort ${|}
  ReadRegStr $KasnakOldVersion SHCTX "${UNINSTKEY}" "DisplayVersion"
  nsis_tauri_utils::SemverCompare "${VERSION}" $KasnakOldVersion
  Pop $R9 ; 1: this setup is newer, 0: the same version, -1: older
  !insertmacro MUI_HEADER_TEXT "$(kasnakMaintTitle)" "$(kasnakMaintSubtitle)"
  nsDialogs::Create 1018
  Pop $R0
  ${IfThen} $(^RTL) = 1 ${|} nsDialogs::SetRTL $(^RTL) ${|}
  ${If} $R9 < 0
    ${NSD_CreateLabel} 0 0 100% 24u "$(kasnakMaintNewer)"
  ${Else}
    ${NSD_CreateLabel} 0 0 100% 24u "$(kasnakMaintText)"
  ${EndIf}
  Pop $R0

  StrCpy $KasnakRepairRadio 0
  StrCpy $R2 44u ; where Uninstall goes
  ${If} $R9 > 0
    ${NSD_CreateRadioButton} 30u 30u -30u 10u "$(kasnakMaintUpdate)"
    Pop $R1
    ${NSD_CreateRadioButton} 30u 44u -30u 10u "$(kasnakMaintRepair)"
    Pop $KasnakRepairRadio
    StrCpy $R2 58u
  ${ElseIf} $R9 = 0
    ${NSD_CreateRadioButton} 30u 30u -30u 10u "$(kasnakMaintRepair)"
    Pop $KasnakRepairRadio
    StrCpy $R1 $KasnakRepairRadio
  ${Else}
    ${NSD_CreateRadioButton} 30u 30u -30u 10u "$(kasnakMaintOlder)"
    Pop $R1
  ${EndIf}
  ${NSD_CreateRadioButton} 30u $R2 -30u 10u "$(kasnakMaintUninstall)"
  Pop $KasnakUninstallRadio

  ${NSD_CreateLabel} 0 78u 100% 30u "$(kasnakMaintFolder)"
  Pop $R0
  ${NSD_CreateText} 0 112u 100% 12u "$INSTDIR"
  Pop $R0
  SendMessage $R0 ${EM_SETREADONLY} 1 0

  GetDlgItem $R0 $HWNDPARENT 3 ; Back: every page before this one is skipped
  EnableWindow $R0 0
  ${If} $R9 < 0
    ; Nothing chosen: Next waits for a choice, Enter presses Cancel.
    ${NSD_OnClick} $R1 KasnakMaintenanceChosen
    ${NSD_OnClick} $KasnakUninstallRadio KasnakMaintenanceChosen
    GetDlgItem $R0 $HWNDPARENT 1
    EnableWindow $R0 0
    GetDlgItem $R0 $HWNDPARENT 2
    ${NSD_SetFocus} $R0
  ${Else}
    ${NSD_Check} $R1
    ${NSD_SetFocus} $R1
  ${EndIf}
  nsDialogs::Show
FunctionEnd

Function KasnakMaintenanceChosen
  Pop $R0
  GetDlgItem $R0 $HWNDPARENT 1
  EnableWindow $R0 1
FunctionEnd

Function KasnakMaintenanceLeave
  ${NSD_GetState} $KasnakUninstallRadio $R0
  ${If} $R0 = ${BST_CHECKED}
    ReadRegStr $R1 SHCTX "${UNINSTKEY}" "UninstallString"
    StrCpy $R1 $R1 -1 1 ; drop the quotes
    ${GetParent} $R1 $R2
    HideWindow
    ClearErrors
    ExecWait '"$R1" _?=$R2' $R0 ; in place (_?=), so that this setup waits for it
    BringToFront
    ${IfThen} ${Errors} ${|} StrCpy $R0 2 ${|}
    ${If} $R0 = 0
    ${AndIfNot} ${FileExists} "$R2\${MAINBINARYNAME}.exe"
      ; Run in place, the uninstaller cannot delete itself and its folder.
      Delete "$R2\uninstall.exe"
      RMDir "$R2"
      Quit
    ${EndIf}
    ${If} $R0 <> 1 ; 1: the uninstaller was cancelled
      MessageBox MB_ICONEXCLAMATION "$(unableToUninstall)"
    ${EndIf}
    Abort ; stay on this page
  ${EndIf}
  ; Update, repair or the older version: in place, never uninstalled first (Tauri's "uninstall
  ; first?" page is skipped). Update mode keeps the shortcuts as they are; a repair writes them.
  ${NSD_GetState} $KasnakRepairRadio $R0
  ${If} $R0 = ${BST_CHECKED}
    StrCpy $UpdateMode 0
  ${Else}
    StrCpy $UpdateMode 1
  ${EndIf}
FunctionEnd

; The Finish page ("Run Kasnak", checked) ends every run by hand, an update or repair too; never a
; passive one. Its "Create desktop shortcut" box does nothing in update mode, so it is hidden there.
Function KasnakFinishPre
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
FunctionEnd
Function KasnakFinishShow
  ${If} $UpdateMode = 1
    ${NSD_Uncheck} $mui.FinishPage.ShowReadme
    ShowWindow $mui.FinishPage.ShowReadme ${SW_HIDE}
  ${EndIf}
FunctionEnd
