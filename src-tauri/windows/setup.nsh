!include "nsDialogs.nsh"
!include "WinVer.nsh"

Var EekrExisting
Var EekrAdvanced
Var EekrDesktop
Var EekrStartMenu
Var EekrUpdates
Var EekrQuickRadio
Var EekrAdvancedRadio
Var EekrDesktopCheckbox
Var EekrStartMenuCheckbox
Var EekrUpdatesCheckbox
Var EekrRequiredMiB
Var EekrFreeMiB
Var EekrDiskText
Var EekrRemoveSettings
Var EekrRemoveCache
Var EekrRemoveJava
Var EekrRemoveShared
Var EekrRemoveWorlds
Var EekrData

!macro EekrSetupFunctions

Function eekrCheckWindows
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "$(eekrWindows)"
    Abort
  ${EndIf}
  !if "${ARCH}" == "x64"
    ${IfNot} ${RunningX64}
      MessageBox MB_OK|MB_ICONSTOP "$(eekrWindows)"
      Abort
    ${EndIf}
  !endif
FunctionEnd

Function eekrReadInstallChoices
  StrCpy $EekrAdvanced ${BST_UNCHECKED}
  StrCpy $EekrDesktop ${BST_CHECKED}
  StrCpy $EekrStartMenu ${BST_CHECKED}
  StrCpy $EekrUpdates ${BST_CHECKED}
  ReadRegStr $EekrExisting SHCTX "${UNINSTKEY}" "DisplayVersion"
  ClearErrors
  ReadRegDWORD $0 SHCTX "${MANUPRODUCTKEY}" "DesktopShortcut"
  ${IfNot} ${Errors}
    StrCpy $EekrDesktop $0
  ${EndIf}
  ClearErrors
  ReadRegDWORD $0 SHCTX "${MANUPRODUCTKEY}" "StartMenuShortcut"
  ${IfNot} ${Errors}
    StrCpy $EekrStartMenu $0
  ${EndIf}
  ClearErrors
  ReadRegDWORD $0 HKCU "${MANUPRODUCTKEY}" "AutomaticUpdates"
  ${IfNot} ${Errors}
    StrCpy $EekrUpdates $0
  ${EndIf}
FunctionEnd

Function eekrWelcomeShow
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:$(eekrStart)"
FunctionEnd

Function eekrDiskSpace
  IntOp $EekrRequiredMiB ${ESTIMATEDSIZE} + 1023
  IntOp $EekrRequiredMiB $EekrRequiredMiB / 1024
  StrCpy $EekrFreeMiB "—"
  StrCpy $0 "$INSTDIR"
  ${DoWhile} $0 != ""
    System::Call 'kernel32::GetDiskFreeSpaceExW(w r0, *l .r1, p 0, p 0) i .r2'
    ${If} $2 == 1
      System::Int64Op $1 / 1048576
      Pop $EekrFreeMiB
      ${ExitDo}
    ${EndIf}
    ${GetParent} "$0" $3
    ${If} $3 == "$0"
      ${ExitDo}
    ${EndIf}
    StrCpy $0 "$3"
  ${Loop}
  StrCpy $EekrDiskText "$(eekrDiskSpace)"
FunctionEnd

Function eekrOptions
  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "$(eekrOptionsTitle)" "$(eekrOptionsSubtitle)"
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  Call eekrDiskSpace
  ${NSD_CreateLabel} 0 0 100% 11u "$EekrDiskText"
  Pop $0
  ${NSD_CreateRadioButton} 0 19u 100% 12u "$(eekrQuick)"
  Pop $EekrQuickRadio
  ${NSD_OnClick} $EekrQuickRadio eekrSetAdvanced
  ${NSD_CreateRadioButton} 0 34u 100% 12u "$(eekrAdvanced)"
  Pop $EekrAdvancedRadio
  ${NSD_OnClick} $EekrAdvancedRadio eekrSetAdvanced
  ${If} $EekrAdvanced == ${BST_CHECKED}
    ${NSD_Check} $EekrAdvancedRadio
  ${Else}
    ${NSD_Check} $EekrQuickRadio
  ${EndIf}
  ${NSD_CreateCheckbox} 11u 52u -11u 11u "$(createDesktop)"
  Pop $EekrDesktopCheckbox
  ${NSD_SetState} $EekrDesktopCheckbox $EekrDesktop
  ${NSD_CreateCheckbox} 11u 66u -11u 11u "$(eekrStartMenu)"
  Pop $EekrStartMenuCheckbox
  ${NSD_SetState} $EekrStartMenuCheckbox $EekrStartMenu
  ${NSD_CreateCheckbox} 11u 80u -11u 11u "$(eekrUpdates)"
  Pop $EekrUpdatesCheckbox
  ${NSD_SetState} $EekrUpdatesCheckbox $EekrUpdates
  ${NSD_CreateLabel} 0 104u 100% 22u "$(eekrCurrentUser)"
  Pop $0
  Push 0
  Call eekrSetAdvanced
  nsDialogs::Show
FunctionEnd

Function eekrSetAdvanced
  Pop $0
  ${NSD_GetState} $EekrAdvancedRadio $0
  EnableWindow $EekrDesktopCheckbox $0
  EnableWindow $EekrStartMenuCheckbox $0
  ${If} $EekrExisting != ""
    EnableWindow $EekrUpdatesCheckbox 0
  ${Else}
    EnableWindow $EekrUpdatesCheckbox $0
  ${EndIf}
FunctionEnd

Function eekrOptionsLeave
  ${NSD_GetState} $EekrAdvancedRadio $EekrAdvanced
  ${NSD_GetState} $EekrDesktopCheckbox $EekrDesktop
  ${NSD_GetState} $EekrStartMenuCheckbox $EekrStartMenu
  ${NSD_GetState} $EekrUpdatesCheckbox $EekrUpdates
FunctionEnd

Function eekrDirectoryPre
  Call SkipIfPassive
  ${If} $EekrAdvanced <> ${BST_CHECKED}
  ${OrIf} $EekrExisting != ""
    Abort
  ${EndIf}
FunctionEnd

Function eekrStartMenuPre
  Call SkipIfPassive
  ${If} $EekrAdvanced <> ${BST_CHECKED}
  ${OrIf} $EekrStartMenu <> ${BST_CHECKED}
    Abort
  ${EndIf}
FunctionEnd

Function eekrWriteInstallChoices
  ${If} $EekrStartMenu == ${BST_CHECKED}
    !insertmacro MUI_STARTMENU_WRITE_BEGIN Application
      Call CreateOrUpdateStartMenuShortcut
    !insertmacro MUI_STARTMENU_WRITE_END
  ${ElseIf} $UpdateMode <> 1
    !insertmacro MUI_STARTMENU_GETFOLDER Application $AppStartMenuFolder
    !insertmacro IsShortcutTarget "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}
  ${If} $EekrDesktop == ${BST_CHECKED}
    Call CreateOrUpdateDesktopShortcut
  ${ElseIf} $UpdateMode <> 1
    !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$DESKTOP\${PRODUCTNAME}.lnk"
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}
  ${If} $UpdateMode <> 1
    WriteRegDWORD SHCTX "${MANUPRODUCTKEY}" "DesktopShortcut" $EekrDesktop
    WriteRegDWORD SHCTX "${MANUPRODUCTKEY}" "StartMenuShortcut" $EekrStartMenu
    ${If} $EekrExisting == ""
      WriteRegDWORD HKCU "${MANUPRODUCTKEY}" "AutomaticUpdates" $EekrUpdates
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.eekrConfirm
  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "$(eekrUninstall)" "$(eekrUninstallDescription)"
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ReadRegDWORD $EekrRequiredMiB SHCTX "${UNINSTKEY}" "EstimatedSize"
  IntOp $EekrRequiredMiB $EekrRequiredMiB / 1024
  ${NSD_CreateLabel} 0 0 100% 12u "$(eekrFreeing)"
  Pop $0
  ${NSD_CreateCheckbox} 0 20u 100% 11u "$(eekrDeleteSettings)"
  Pop $EekrRemoveSettings
  ${NSD_CreateCheckbox} 0 36u 100% 11u "$(eekrDeleteCache)"
  Pop $EekrRemoveCache
  ${NSD_CreateCheckbox} 0 52u 100% 11u "$(eekrDeleteJava)"
  Pop $EekrRemoveJava
  ${NSD_CreateCheckbox} 0 68u 100% 11u "$(eekrDeleteShared)"
  Pop $EekrRemoveShared
  ${NSD_CreateCheckbox} 0 84u 100% 11u "$(eekrDeleteWorlds)"
  Pop $EekrRemoveWorlds
  ${NSD_CreateLabel} 0 105u 100% 25u "$(eekrOwnFolders)"
  Pop $0
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:$(eekrUninstall)"
  nsDialogs::Show
FunctionEnd

Function un.eekrConfirmLeave
  ${NSD_GetState} $EekrRemoveWorlds $0
  ${If} $0 == ${BST_CHECKED}
    MessageBox MB_YESNO|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "$(eekrConfirmWorlds)" IDYES +2
    Abort
  ${EndIf}
  ${NSD_GetState} $EekrRemoveSettings $EekrRemoveSettings
  ${NSD_GetState} $EekrRemoveCache $EekrRemoveCache
  ${NSD_GetState} $EekrRemoveJava $EekrRemoveJava
  ${NSD_GetState} $EekrRemoveShared $EekrRemoveShared
  StrCpy $EekrRemoveWorlds $0
FunctionEnd

Function un.eekrCleanup
  SetShellVarContext current
  StrCpy $EekrData "$LOCALAPPDATA\${BUNDLEID}"
  ${If} $EekrRemoveSettings == ${BST_CHECKED}
    !insertmacro EekrDelete "launcher.json"
    !insertmacro EekrDelete "launcher.sqlite3"
    !insertmacro EekrDelete "launcher.sqlite3-wal"
    !insertmacro EekrDelete "launcher.sqlite3-shm"
    DeleteRegValue HKCU "${MANUPRODUCTKEY}" "AutomaticUpdates"
  ${EndIf}
  ${If} $EekrRemoveCache == ${BST_CHECKED}
    !insertmacro EekrDelete "cache"
    !insertmacro EekrDelete "EBWebView\Default\Cache"
    !insertmacro EekrDelete "EBWebView\Default\Code Cache"
    !insertmacro EekrDelete "EBWebView\Default\GPUCache"
  ${EndIf}
  ${If} $EekrRemoveJava == ${BST_CHECKED}
    !insertmacro EekrDelete "game\runtime"
  ${EndIf}
  ${If} $EekrRemoveShared == ${BST_CHECKED}
    !insertmacro EekrDelete "game\assets"
    !insertmacro EekrDelete "game\libraries"
    !insertmacro EekrDelete "game\versions"
    !insertmacro EekrDelete "game\mods"
    !insertmacro EekrDelete "game\resourcepacks"
    !insertmacro EekrDelete "game\shaderpacks"
  ${EndIf}
  ${If} $EekrRemoveWorlds == ${BST_CHECKED}
    !insertmacro EekrDelete "game\profiles"
    !insertmacro EekrDelete "game\saves"
  ${EndIf}
FunctionEnd

!macroend

!macro EekrDelete Relative
  Push "$EekrData\${Relative}"
  Call un.eekrSafeDelete
!macroend

; Only the fixed paths above are passed here. Check every ancestor within app data
; before deleting and refuse junctions, symbolic links and mount points.
Function un.eekrSafeDelete
  Exch $0
  Push $1
  Push $2
  Push $3
  StrCpy $1 "$0"
  ${Do}
    System::Call 'kernel32::GetFileAttributesW(w r1) i .r2'
    ${If} $2 == -1
      Goto eekr_safe_return
    ${EndIf}
    IntOp $2 $2 & 0x400
    ${If} $2 != 0
      Goto eekr_safe_return
    ${EndIf}
    ${If} $1 == "$EekrData"
      ${ExitDo}
    ${EndIf}
    ${GetParent} "$1" $3
    ${If} $3 == "$1"
    ${OrIf} $3 == ""
      Goto eekr_safe_return
    ${EndIf}
    StrCpy $1 "$3"
  ${Loop}
  Push "$0"
  Call un.eekrRemoveTree
  eekr_safe_return:
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

Function un.eekrRemoveTree
  Exch $0
  Push $1
  Push $2
  Push $3
  System::Call 'kernel32::GetFileAttributesW(w r0) i .r1'
  ${If} $1 == -1
    Goto eekr_tree_return
  ${EndIf}
  IntOp $2 $1 & 0x400
  ${If} $2 != 0
    Goto eekr_tree_return
  ${EndIf}
  IntOp $2 $1 & 0x10
  ${If} $2 = 0
    Delete "$0"
    Goto eekr_tree_return
  ${EndIf}
  ClearErrors
  FindFirst $2 $3 "$0\*"
  ${IfNot} ${Errors}
    ${DoWhile} $3 != ""
      ${If} $3 != "."
      ${AndIf} $3 != ".."
        Push "$0\$3"
        Call un.eekrRemoveTree
      ${EndIf}
      FindNext $2 $3
    ${Loop}
    FindClose $2
  ${EndIf}
  RMDir "$0"
  eekr_tree_return:
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd
