; Pebble Native (experimental): per-user installer, no admin.
;   makensis /DVERSION=0.1.0 native-rs\installer\PebbleNative.nsi      (run from the repo root, after cargo build --release)
; Silent install: PebbleNative-Setup-0.1.0.exe /S
;
; NOTE: the Start-menu shortcut should carry the AppUserModelID dev.pebble.native so Windows toasts work. Stock NSIS
; can't set it (it needs the WinShell plugin), so the app does it at first start instead: it sets the process AUMID and
; stamps this shortcut's System.AppUserModel.ID property if it is missing.
!ifndef VERSION
  !error "pass /DVERSION=x.y.z"
!endif

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

Name "Pebble Native"
OutFile "..\..\native-rs\target\PebbleNative-Setup-${VERSION}.exe"
Unicode true
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Pebble Native"
InstallDirRegKey HKCU "Software\Pebble Native" "InstallDir"
SetCompressor /SOLID lzma

!define APP_EXE "PebbleNative.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PebbleNative"

!define MUI_ICON "..\..\build\icons\lavender.ico"
!define MUI_UNICON "..\..\build\icons\lavender.ico"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Pebble Native (experimental)"
VIAddVersionKey "CompanyName" "Yousef Ghanem"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "Pebble Native installer"

; the app asks the running copy to quit; give it a moment to release the exe
!macro QuitRunning
  IfFileExists "$INSTDIR\${APP_EXE}" 0 +3
    ExecWait '"$INSTDIR\${APP_EXE}" --quit'
    Sleep 1000
!macroend

Section "Pebble Native"
  !insertmacro QuitRunning
  SetOutPath "$INSTDIR"
  File "..\target\release\${APP_EXE}"
  File "/oname=icon.ico" "..\..\build\icons\lavender.ico"
  ; the chat apps' browser extension, loaded unpacked from here (Settings -> Pip's chat -> Open folder)
  SetOutPath "$INSTDIR\extension"
  File "..\..\extensions\chat\*.*"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateShortcut "$SMPROGRAMS\Pebble Native.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icon.ico"

  WriteRegStr HKCU "Software\Pebble Native" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "Pebble Native (experimental)"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Yousef Ghanem"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" $0
SectionEnd

; interactive installs open the app; silent ones (the updater's) leave that to the app's own restart
Function .onInstSuccess
  ${IfNot} ${Silent}
    Exec '"$INSTDIR\${APP_EXE}"'
  ${EndIf}
FunctionEnd

Section "Uninstall"
  !insertmacro QuitRunning
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\icon.ico"
  RMDir /r "$INSTDIR\extension"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Pebble Native.lnk"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\Pebble Native"
  ; user data in %APPDATA%\Pebble Native is kept
SectionEnd
