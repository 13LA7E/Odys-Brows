; Constellations Windows Installer (NSIS Script, P9-01, EDGE_CASES §13).
; Builds a user-level installer (no admin rights needed), installs to %LOCALAPPDATA%\Programs\Constellations.
;
; All or nothing (Q-42): the new version is unpacked beside the old one first. Then the installer waits
; until the browser has closed, and only then swaps the files. If anything fails, the old version is put
; back whole. A program file is never skipped: 0.1.8 to 0.1.9 left new screens on an old program that way.
;
; As an update (/UPDATE, or a file called Constellations-Update*, which is what 0.1.9 and older start
; with only /S) it also starts the browser again.

Unicode true
; tools\installer\test_installer.ps1 sets these to build a small copy that shares nothing with a real install.
!ifndef PRODUCT_NAME
  !define PRODUCT_NAME "Constellations"
  !define PRODUCT_APP_PATH "constellations.exe"
!endif
!define PRODUCT_VERSION "0.1.11"
!ifndef PAYLOAD
  !define PAYLOAD "..\..\out\installer\payload"
!endif
!ifndef OUTPUT
  !define OUTPUT "..\..\out\installer\Constellations-Setup-${PRODUCT_VERSION}.exe"
!endif
; How long to wait for the browser to close.
!ifndef WAIT_SECONDS
  !define WAIT_SECONDS 60
!endif
!define PRODUCT_PUBLISHER "Constellations Authors"
!define PRODUCT_WEB_SITE "https://github.com/13LA7E/Odys-Brows"
!define PRODUCT_DIR_REGKEY "Software\Microsoft\Windows\CurrentVersion\App Paths\${PRODUCT_APP_PATH}"
!define PRODUCT_UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"

Name "${PRODUCT_NAME} ${PRODUCT_VERSION}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\${PRODUCT_NAME}"
RequestExecutionLevel user
; A file that can't be unpacked ends a silent install instead of being left out.
AllowSkipFiles off

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

; Interface Settings
!define MUI_ABORTWARNING
!define MUI_ICON "constellations.ico"
!define MUI_UNICON "constellations.ico"

; Pages
!insertmacro MUI_PAGE_WELCOME
; No directory page: the uninstaller removes $INSTDIR whole, so it must be a folder of our own.
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\constellations.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start Constellations now"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Var Update   ; "1": started by the browser's own updater
Var Locked   ; "1": the browser still has its program files open
Var Failed   ; "1": the swap went wrong

!define NEW "$INSTDIR\.new"
!define OLD "$INSTDIR\.old"
!define DONE "$INSTDIR\.replaced"

Function .onInit
  StrCpy $Update "0"
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $Update "1"
  ${EndIf}
  StrCpy $1 $EXEFILE 21
  ${If} $1 == "Constellations-Update"
    StrCpy $Update "1"
  ${EndIf}
FunctionEnd

; Windows refuses to open a running program for writing. Nothing is written.
!macro CheckLocked file
  ${If} ${FileExists} "$INSTDIR\${file}"
    ClearErrors
    FileOpen $0 "$INSTDIR\${file}" a
    ${If} ${Errors}
      StrCpy $Locked "1"
    ${Else}
      FileClose $0
    ${EndIf}
  ${EndIf}
!macroend

Function CheckRunning
  StrCpy $Locked "0"
  !insertmacro CheckLocked "constellations.exe"
  !insertmacro CheckLocked "constellations.dll"
  !insertmacro CheckLocked "libcef.dll"
  !insertmacro CheckLocked "chrome_elf.dll"
FunctionEnd

Function WaitUntilClosed
  IntOp $1 ${WAIT_SECONDS} * 4
  ${Do}
    Call CheckRunning
    ${If} $Locked == "0"
      ${Break}
    ${EndIf}
    IntOp $1 $1 - 1
    ${If} $1 <= 0
      ${Break}
    ${EndIf}
    Sleep 250
  ${Loop}
FunctionEnd

; Moves every entry of .new into place and what was there to .old. On the first failure it stops.
Function SwapIn
  StrCpy $Failed "0"
  FindFirst $1 $2 "${NEW}\*"
  ${DoWhile} $2 != ""
    ${If} $2 != "."
    ${AndIf} $2 != ".."
      ClearErrors
      ${If} ${FileExists} "$INSTDIR\$2"
        Rename "$INSTDIR\$2" "${OLD}\$2"
      ${EndIf}
      ${IfNot} ${Errors}
        Rename "${NEW}\$2" "$INSTDIR\$2"
      ${EndIf}
      ${If} ${Errors}
        StrCpy $Failed "1"
        ${Break}
      ${EndIf}
    ${EndIf}
    FindNext $1 $2
  ${Loop}
  FindClose $1
  ; Every entry must have moved: this only removes an empty folder.
  SetOutPath "$INSTDIR"
  RMDir "${NEW}"
  ${If} ${FileExists} "${NEW}\*"
    StrCpy $Failed "1"
  ${EndIf}
FunctionEnd

; Puts everything in .old back where it was.
Function PutBack
  FindFirst $1 $2 "${OLD}\*"
  ${DoWhile} $2 != ""
    ${If} $2 != "."
    ${AndIf} $2 != ".."
      ${If} ${FileExists} "$INSTDIR\$2\*"
        RMDir /r "$INSTDIR\$2"
      ${Else}
        Delete "$INSTDIR\$2"
      ${EndIf}
      Rename "${OLD}\$2" "$INSTDIR\$2"
    ${EndIf}
    FindNext $1 $2
  ${Loop}
  FindClose $1
FunctionEnd

; Nothing was changed: say so to a person, start the old version again after an update, and stop.
Function GiveUp
  Pop $3
  SetOutPath "$TEMP"
  RMDir /r "${NEW}"
  RMDir "${OLD}"
  SetErrorLevel 2
  ${If} $Update == "1"
    ${If} ${FileExists} "$INSTDIR\constellations.exe"
      Exec '"$INSTDIR\constellations.exe"'
    ${EndIf}
    MessageBox MB_OK|MB_ICONEXCLAMATION "$3"
  ${Else}
    MessageBox MB_OK|MB_ICONEXCLAMATION "$3" /SD IDOK
  ${EndIf}
  Abort "$3"
FunctionEnd

Section "MainSection" SEC01
  ; What an install that was cut off left behind. A full .old means it stopped inside the swap.
  ${If} ${FileExists} "${OLD}\*"
    Call WaitUntilClosed
    ${If} $Locked == "0"
      Call PutBack
    ${EndIf}
    RMDir "${OLD}"
  ${EndIf}
  RMDir /r "${NEW}"
  RMDir /r "${DONE}"

  ClearErrors
  SetOverwrite on
  SetOutPath "${NEW}"
  File /r "${PAYLOAD}\*.*"
  SetOutPath "$INSTDIR"
  ${If} ${Errors}
    Push "Constellations could not be unpacked. Is the disk full? Nothing was changed."
    Call GiveUp
  ${EndIf}

  ${Do}
    Call WaitUntilClosed
    ${If} $Locked == "0"
      ${Break}
    ${EndIf}
    ${If} $Update == "1"
    ${OrIf} ${Silent}
      Push "Constellations was not updated, because it is still open. Nothing was changed. Close all its windows, also private ones, and update again."
      Call GiveUp
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Constellations is still open. Close all its windows, also private ones, and try again." IDRETRY +3
      Push "Constellations was not installed. Nothing was changed."
      Call GiveUp
  ${Loop}

  CreateDirectory "${OLD}"
  Call SwapIn
  ${If} $Failed == "1"
    Call PutBack
    Push "Constellations could not be installed, because Windows would not let its files be replaced. The version you had is still there."
    Call GiveUp
  ${EndIf}
  ; Renamed first: a full .old always means "stopped inside the swap", never "swap finished".
  Rename "${OLD}" "${DONE}"
  RMDir /r "${DONE}"

  ; Left by tools\installer\install_local.ps1 (0.1.0): its uninstaller and a second Start menu entry.
  Delete "$INSTDIR\uninstall.ps1"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}.lnk"

  ; Create shortcuts
  CreateDirectory "$SMPROGRAMS\${PRODUCT_NAME}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk" "$INSTDIR\constellations.exe"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\Uninstall.lnk" "$INSTDIR\uninstall.exe"
  CreateShortcut "$DESKTOP\${PRODUCT_NAME}.lnk" "$INSTDIR\constellations.exe"

  ; Register in Add/Remove Programs
  WriteRegStr HKCU "${PRODUCT_DIR_REGKEY}" "" "$INSTDIR\constellations.exe"
  WriteRegStr HKCU "${PRODUCT_UNINST_KEY}" "DisplayName" "${PRODUCT_NAME}"
  WriteRegStr HKCU "${PRODUCT_UNINST_KEY}" "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${PRODUCT_UNINST_KEY}" "DisplayIcon" "$INSTDIR\constellations.exe"
  WriteRegStr HKCU "${PRODUCT_UNINST_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "${PRODUCT_UNINST_KEY}" "Publisher" "${PRODUCT_PUBLISHER}"
  WriteRegStr HKCU "${PRODUCT_UNINST_KEY}" "URLInfoAbout" "${PRODUCT_WEB_SITE}"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  ${If} $Update == "1"
    Exec '"$INSTDIR\constellations.exe"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\Uninstall.lnk"
  RMDir "$SMPROGRAMS\${PRODUCT_NAME}"

  ; Ask user whether to remove personal profile data (EDGE_CASES §13)
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Do you want to delete your browsing profile, bookmarks, and settings?" /SD IDNO IDNO keep_profile
    RMDir /r "$LOCALAPPDATA\${PRODUCT_NAME}"
  keep_profile:

  RMDir /r "$INSTDIR"

  DeleteRegKey HKCU "${PRODUCT_UNINST_KEY}"
  DeleteRegKey HKCU "${PRODUCT_DIR_REGKEY}"
SectionEnd
