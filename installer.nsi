Unicode true
; Build with: makensis /DVERSION=1.2.3 /DDIST=folder installer.nsi
; DIST holds SongLight.exe, README.txt, LICENSE.txt and THIRD_PARTY_LICENSES.txt, and receives the installer.
!include MUI2.nsh
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SongLight"
Name "SongLight"
OutFile "${DIST}/SongLight-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\SongLight"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion ${VERSION}.0
VIAddVersionKey ProductName "SongLight"
VIAddVersionKey FileDescription "SongLight installer"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey LegalCopyright "Copyright 2026 LifespanSoftware.com"
VIAddVersionKey CompanyName "LifespanSoftware.com"
!define MUI_ICON "assets/icon.ico"
!define MUI_UNICON "assets/icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\SongLight.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open SongLight"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Ask a running copy to close, so its files can be replaced.
!macro CloseApp
  nsExec::Exec 'taskkill /IM SongLight.exe'
  Pop $0
  ${If} $0 == 0
    Sleep 2500
  ${EndIf}
!macroend

Section
  !insertmacro CloseApp
  SetOutPath "$INSTDIR"
  File "${DIST}/SongLight.exe"
  File "${DIST}/README.txt"
  File "${DIST}/LICENSE.txt"
  File "${DIST}/THIRD_PARTY_LICENSES.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\SongLight.lnk" "$INSTDIR\SongLight.exe"
  CreateShortcut "$DESKTOP\SongLight.lnk" "$INSTDIR\SongLight.exe"
  WriteRegStr HKCU "${KEY}" DisplayName "SongLight"
  WriteRegStr HKCU "${KEY}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${KEY}" Publisher "LifespanSoftware.com"
  WriteRegStr HKCU "${KEY}" URLInfoAbout "https://lifespansoftware.com/"
  WriteRegStr HKCU "${KEY}" DisplayIcon "$INSTDIR\SongLight.exe"
  WriteRegStr HKCU "${KEY}" UninstallString '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" EstimatedSize 8500
  WriteRegDWORD HKCU "${KEY}" NoModify 1
  WriteRegDWORD HKCU "${KEY}" NoRepair 1
SectionEnd

; Settings in %APPDATA%\SongLight are kept, so a reinstall picks up where you left off.
Section Uninstall
  !insertmacro CloseApp
  Delete "$INSTDIR\SongLight.exe"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD_PARTY_LICENSES.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\SongLight.lnk"
  Delete "$DESKTOP\SongLight.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
