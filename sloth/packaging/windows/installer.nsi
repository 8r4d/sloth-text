; Sloth's Windows installer (NSIS). Built by .github/workflows/release.yml:
;   makensis /DVERSION=1.3.0 /DEXE=path\to\sloth.exe /DOUT=Setup.exe installer.nsi
; Installs for you alone (no administrator needed) in your own Programs
; folder, with a Start menu shortcut, an entry in Settings > Apps to
; uninstall it, and Sloth in Explorer's "Open with" menu for text files.
; Uninstalling leaves your files and settings.

Unicode true
!include "MUI2.nsh"

Name "Sloth"
OutFile "${OUT}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Sloth"
InstallDirRegKey HKCU "Software\Sloth" "InstallDir"
BrandingText "Sloth ${VERSION}"

!define MUI_ICON "..\..\icons\Sloth.ico"
!define MUI_UNICON "..\..\icons\Sloth.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Sloth.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Sloth"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sloth"
!define PROGID "Sloth.TextFile"
!define CLASSES "Software\Classes"

; Offers Sloth in "Open with" for one extension (never takes over the default).
!macro OpenWith EXT
  WriteRegStr HKCU "${CLASSES}\${EXT}\OpenWithProgids" "${PROGID}" ""
  WriteRegStr HKCU "${CLASSES}\Applications\Sloth.exe\SupportedTypes" "${EXT}" ""
!macroend
!macro UnOpenWith EXT
  DeleteRegValue HKCU "${CLASSES}\${EXT}\OpenWithProgids" "${PROGID}"
!macroend
!macro Extensions MACRO
  !insertmacro ${MACRO} ".txt"
  !insertmacro ${MACRO} ".text"
  !insertmacro ${MACRO} ".md"
  !insertmacro ${MACRO} ".markdown"
  !insertmacro ${MACRO} ".log"
  !insertmacro ${MACRO} ".csv"
  !insertmacro ${MACRO} ".json"
  !insertmacro ${MACRO} ".xml"
  !insertmacro ${MACRO} ".yaml"
  !insertmacro ${MACRO} ".yml"
  !insertmacro ${MACRO} ".toml"
  !insertmacro ${MACRO} ".ini"
  !insertmacro ${MACRO} ".cfg"
  !insertmacro ${MACRO} ".conf"
  !insertmacro ${MACRO} ".html"
  !insertmacro ${MACRO} ".css"
  !insertmacro ${MACRO} ".js"
  !insertmacro ${MACRO} ".ts"
  !insertmacro ${MACRO} ".py"
  !insertmacro ${MACRO} ".rs"
  !insertmacro ${MACRO} ".c"
  !insertmacro ${MACRO} ".h"
  !insertmacro ${MACRO} ".cpp"
  !insertmacro ${MACRO} ".sh"
  !insertmacro ${MACRO} ".ps1"
  !insertmacro ${MACRO} ".bat"
!macroend

Section "Sloth"
  SetOutPath "$INSTDIR"
  File "/oname=Sloth.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\Uninstall Sloth.exe"
  CreateShortcut "$SMPROGRAMS\Sloth.lnk" "$INSTDIR\Sloth.exe"
  WriteRegStr HKCU "Software\Sloth" "InstallDir" "$INSTDIR"

  ; "Open with": a file type for Sloth, offered for the extensions above,
  ; and Sloth listed under "Choose another app" for any file.
  WriteRegStr HKCU "${CLASSES}\${PROGID}" "" "Text Document"
  WriteRegStr HKCU "${CLASSES}\${PROGID}\DefaultIcon" "" '"$INSTDIR\Sloth.exe",0'
  WriteRegStr HKCU "${CLASSES}\${PROGID}\shell\open\command" "" '"$INSTDIR\Sloth.exe" "%1"'
  WriteRegStr HKCU "${CLASSES}\Applications\Sloth.exe" "FriendlyAppName" "Sloth"
  WriteRegStr HKCU "${CLASSES}\Applications\Sloth.exe\shell\open\command" "" '"$INSTDIR\Sloth.exe" "%1"'
  !insertmacro Extensions OpenWith
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Sloth"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Brad Salomons"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\Sloth.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall Sloth.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\Sloth.exe"
  Delete "$INSTDIR\Uninstall Sloth.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Sloth.lnk"
  !insertmacro Extensions UnOpenWith
  DeleteRegKey HKCU "${CLASSES}\${PROGID}"
  DeleteRegKey HKCU "${CLASSES}\Applications\Sloth.exe"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\Sloth"
SectionEnd
