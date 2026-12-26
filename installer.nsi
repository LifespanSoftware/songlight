Unicode true
; Build with: makensis /DVERSION=1.2.3 /DDIST=folder installer.nsi
; DIST holds SongLight.exe, README.txt, LICENSE.txt and THIRD_PARTY_LICENSES.txt, and receives the installer.
!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SongLight"
Name "SongLight"
OutFile "SongLight-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\SongLight"
InstallDirRegKey HKCU "${KEY}" InstallLocation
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

; The app starts this with /S /UPDATE as it closes, plus /RESTART to open it again.
; From here on, files come from DIST.
!cd "${DIST}"
Var Upgrade

Section
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${If} ${Errors}
    !insertmacro CloseApp
  ${EndIf}
  StrCpy $Upgrade 0
  ${If} ${FileExists} "$INSTDIR\SongLight.exe"
    StrCpy $Upgrade 1
    ; Wait up to 20 seconds for the running copy to finish.
    ${For} $1 1 80
      ClearErrors
      FileOpen $2 "$INSTDIR\SongLight.exe" a
      ${IfNot} ${Errors}
        FileClose $2
        ${Break}
      ${EndIf}
      Sleep 250
    ${Next}
    ${If} ${Errors}
      ${IfNot} ${Silent}
        MessageBox MB_ICONEXCLAMATION "SongLight is still open. Close it, then run this installer again."
      ${EndIf}
      Abort "SongLight is still open"
    ${EndIf}
  ${EndIf}
  SetOutPath "$INSTDIR"
  ; Unpack beside the old copy, then swap, so a power cut can't leave half a program.
  File "/oname=SongLight.new" "SongLight.exe"
  Delete "$INSTDIR\SongLight.exe"
  Rename "$INSTDIR\SongLight.new" "$INSTDIR\SongLight.exe"
  File "README.txt"
  File "LICENSE.txt"
  File "THIRD_PARTY_LICENSES.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  ${If} $Upgrade == 0
    CreateShortcut "$SMPROGRAMS\SongLight.lnk" "$INSTDIR\SongLight.exe"
    CreateShortcut "$DESKTOP\SongLight.lnk" "$INSTDIR\SongLight.exe"
  ${EndIf}
  WriteRegStr HKCU "${KEY}" InstallLocation "$INSTDIR"
  WriteRegStr HKCU "${KEY}" DisplayName "SongLight"
  WriteRegStr HKCU "${KEY}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${KEY}" Publisher "LifespanSoftware.com"
  WriteRegStr HKCU "${KEY}" URLInfoAbout "https://lifespansoftware.com/"
  WriteRegStr HKCU "${KEY}" DisplayIcon "$INSTDIR\SongLight.exe"
  WriteRegStr HKCU "${KEY}" UninstallString '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" EstimatedSize 8500
  WriteRegDWORD HKCU "${KEY}" NoModify 1
  WriteRegDWORD HKCU "${KEY}" NoRepair 1
  ClearErrors
  ${GetOptions} $R0 "/RESTART" $R1
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\SongLight.exe"'
  ${EndIf}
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
