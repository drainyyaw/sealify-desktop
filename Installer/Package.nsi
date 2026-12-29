Unicode true
RequestExecutionLevel user
SilentInstall silent
SetCompressor /SOLID lzma
Name "Sealify"
OutFile "${OUTPUT}"
Icon "..\App\src-tauri\icons\icon.ico"
UninstallIcon "..\App\src-tauri\icons\icon.ico"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "Win\COM.nsh"

UninstPage uninstConfirm
UninstPage instfiles
LoadLanguageFile "${NSISDIR}\Contrib\Language files\Russian.nlf"
UninstallText "Удалить Sealify? Музыка, тексты песен и настройки останутся на компьютере."

!define APP "$INSTDIR\Sealify.exe"
!define REMOVE "$INSTDIR\Uninstall.exe"
!ifdef TEST_BUILD
  !define LOGIN_KEY "${KEY}-LoginTest"
  !define MENU "$INSTDIR\Start Menu"
  !define DESK "$INSTDIR\Desktop"
!else
  !define LOGIN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
  !define MENU "$SMPROGRAMS\Sealify"
  !define DESK "$DESKTOP\Sealify"
!endif

; A pre-existing shortcut can point to the portable build. Never replace or
; remove that shortcut. $3 receives its current target, or the empty string.
!macro ShortcutTarget link
  StrCpy $3 ""
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("${link}",${STGM_SHARE_DENY_NONE}).r2'
      ${If} $2 = 0
        ${IShellLink::GetPath} $0 '(.r3,${NSIS_MAX_STRLEN},0,0)'
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
!macroend

; Store a number, never a deletable path from the registry. Older setups used
; only the unsuffixed name. Zero means this installation has no shortcut.
!define MAX_LINKS 10
!macro LinkName base
  StrCpy $R0 "${base}.lnk"
  ${If} $R1 > 1
    StrCpy $R0 "${base} ($R1).lnk"
  ${EndIf}
!macroend

!macro FindShortcut base value
  ClearErrors
  ReadRegDWORD $R1 HKCU "${KEY}" "${value}"
  ${If} ${Errors}
    StrCpy $R1 1
  ${EndIf}
  StrCpy $3 ""
  ${If} $R1 >= 1
  ${AndIf} $R1 <= ${MAX_LINKS}
    !insertmacro LinkName "${base}"
    ${If} ${FileExists} "$R0"
      !insertmacro ShortcutTarget "$R0"
    ${EndIf}
  ${EndIf}
!macroend

; Reuse a matching link. Publish the staged shortcut with fail-if-exists so
; a portable, malformed or concurrently created link is never overwritten.
!macro InstallShortcut base value
  !insertmacro FindShortcut "${base}" "${value}"
  ${If} $3 != "${APP}"
    StrCpy $R1 0
    ${If} ${FileExists} "$PLUGINSDIR\Sealify.lnk"
      ${For} $R1 1 ${MAX_LINKS}
        !insertmacro LinkName "${base}"
        System::Call 'kernel32::CopyFileW(w "$PLUGINSDIR\Sealify.lnk", w R0, i 1)i.r2'
        ${If} $2 <> 0
          ${ExitFor}
        ${EndIf}
      ${Next}
      ${If} $R1 > ${MAX_LINKS}
        StrCpy $R1 0
      ${EndIf}
    ${EndIf}
  ${EndIf}
  WriteRegDWORD HKCU "${KEY}" "${value}" $R1
!macroend

!macro RemoveShortcut base value
  !insertmacro FindShortcut "${base}" "${value}"
  ${If} $3 == "${APP}"
    Delete "$R0"
  ${EndIf}
!macroend

Var desktopShortcut
Var lyricsSync
Section "Install"
  SetRegView 64
  SetShellVarContext current
  ${GetParameters} $0
  ${GetOptions} $0 "/StageUpdate" $1
  ${IfNot} ${Errors}
    SetOutPath "$INSTDIR"
    IfErrors fail
    SetOverwrite off
    File /oname=Sealify.exe "${PLAYER}"
    WriteUninstaller "${REMOVE}"
    IfErrors fail
    SetOverwrite on
    SetErrorLevel 0
    Quit
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/Desktop" $1
  ${IfNot} ${Errors}
    StrCpy $desktopShortcut 1
  ${EndIf}
  StrCpy $lyricsSync 0
  ClearErrors
  ${GetOptions} $0 "/LyricsSync" $1
  ${IfNot} ${Errors}
    StrCpy $lyricsSync 1
  ${EndIf}

  ClearErrors
  SetOutPath "$INSTDIR"
  IfErrors fail
  GetTempFileName $4 "$INSTDIR"
  IfErrors fail
  File /oname=$4 "${PLAYER}"
  ${If} ${Errors}
    Delete "$4"
    Goto fail
  ${EndIf}
  System::Call 'kernel32::MoveFileExW(w r4, w "${APP}", i 1)i.r5'
  ${If} $5 == 0
    Delete "$4"
    SetErrorLevel 10
    Abort
  ${EndIf}
  WriteUninstaller "${REMOVE}"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Sealify"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "Publisher" "Sealify"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" '"${APP}"'
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"${REMOVE}"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  StrCpy $6 ${SIZE_KB}
  ${If} $lyricsSync == 1
    IntOp $6 $6 + ${LYRICS_KB}
  ${EndIf}
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $6
  WriteRegDWORD HKCU "${KEY}" "LyricsSync" $lyricsSync
  WriteRegStr HKCU "${KEY}" "LyricsHash" "${LYRICS_HASH}"
  IfErrors fail
  DeleteRegValue HKCU "${KEY}" "LoadBuiltinPlaylists"
  ClearErrors
  InitPluginsDir
  CreateShortcut "$PLUGINSDIR\Sealify.lnk" "${APP}"
  !insertmacro InstallShortcut "${MENU}" "MenuShortcut"
  ${If} $desktopShortcut == 1
    !insertmacro InstallShortcut "${DESK}" "DesktopShortcut"
  ${Else}
    !insertmacro RemoveShortcut "${DESK}" "DesktopShortcut"
    ${If} $3 != "${APP}"
    ${OrIfNot} ${FileExists} "$R0"
      StrCpy $R1 0
    ${EndIf}
    WriteRegDWORD HKCU "${KEY}" "DesktopShortcut" $R1
  ${EndIf}
  SetErrorLevel 0
  Quit
  fail:
    SetErrorLevel 12
    Abort
SectionEnd

Section "Uninstall"
  SetRegView 64
  SetShellVarContext current
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  ${If} $0 != $INSTDIR
    Abort
  ${EndIf}
  ClearErrors
  Delete "${APP}"
  ${If} ${Errors}
    MessageBox MB_ICONSTOP "Закройте Sealify и повторите удаление." /SD IDOK
    Abort
  ${EndIf}
  !insertmacro RemoveShortcut "${MENU}" "MenuShortcut"
  !insertmacro RemoveShortcut "${DESK}" "DesktopShortcut"
  ReadRegDWORD $6 HKCU "${KEY}" "LyricsSync"
  ${If} $6 == 1
  ${AndIf} ${FileExists} "$INSTDIR\LyricsSync\.sealify-lyrics-v1"
    !include "${LYRICS_CLEANUP}"
  ${EndIf}
  ReadRegStr $0 HKCU "${LOGIN_KEY}" "Sealify"
  ${If} $0 == '"${APP}"'
    DeleteRegValue HKCU "${LOGIN_KEY}" "Sealify"
  ${EndIf}
  DeleteRegKey HKCU "${KEY}"
  Delete "${REMOVE}"
  RMDir "$INSTDIR"
SectionEnd
