Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!ifndef REPO_ROOT
  !error "Pass /DREPO_ROOT=<repository> to makensis"
!endif
!ifndef OUTPUT_FILE
  !error "Pass /DOUTPUT_FILE=<installer.exe> to makensis"
!endif

!define APP_NAME "FED — Fast Editor :D"
!define APP_VERSION "Alpha 1a"
!define APP_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FED"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUTPUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\FED"
InstallDirRegKey HKCU "${APP_KEY}" "InstallLocation"
BrandingText "${APP_NAME}"
VIProductVersion "0.1.0.0"
VIAddVersionKey /LANG=1033 "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=1033 "FileDescription" "FED ${APP_VERSION} installer"
VIAddVersionKey /LANG=1033 "FileVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "FED contributors. Apache-2.0 license."

!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Welcome to FED ${APP_VERSION}"
!define MUI_WELCOMEPAGE_TEXT "Install Fast Editor :D for your Windows account.$\r$\n$\r$\nFED will appear in the Start menu and Windows Settings > Apps. Administrator access is not required."
!define MUI_FINISHPAGE_RUN "$INSTDIR\FED.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open FED"
!define MUI_FINISHPAGE_RUN_NOTCHECKED
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${REPO_ROOT}\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "This build of FED requires 64-bit Windows."
    SetErrorLevel 1
    Quit
  ${EndIf}
  SetRegView 64
  SetShellVarContext current
FunctionEnd

Section "FED" SEC_APP
  ; Never silently replace an unrelated executable in a custom destination.
  ${If} ${FileExists} "$INSTDIR\FED.exe"
    ReadRegStr $0 HKCU "${APP_KEY}" "InstallLocation"
    ${If} $0 != $INSTDIR
      MessageBox MB_OK|MB_ICONSTOP "This folder already contains FED.exe. Choose another folder."
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${EndIf}
  SetOutPath "$INSTDIR"
  File /oname=FED.exe "${REPO_ROOT}\target\release\fed.exe"
  File "${REPO_ROOT}\LICENSE"
  File "${REPO_ROOT}\README.md"
  WriteUninstaller "$INSTDIR\Uninstall FED.exe"
  CreateDirectory "$SMPROGRAMS\FED"
  CreateShortcut "$SMPROGRAMS\FED\FED.lnk" "$INSTDIR\FED.exe" "" "$INSTDIR\FED.exe"
  WriteRegStr HKCU "${APP_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${APP_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${APP_KEY}" "Publisher" "louhless"
  WriteRegStr HKCU "${APP_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${APP_KEY}" "DisplayIcon" '"$INSTDIR\FED.exe"'
  WriteRegStr HKCU "${APP_KEY}" "UninstallString" '"$INSTDIR\Uninstall FED.exe"'
  WriteRegStr HKCU "${APP_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall FED.exe" /S'
  WriteRegStr HKCU "${APP_KEY}" "URLInfoAbout" "https://github.com/louhless/FED"
  WriteRegDWORD HKCU "${APP_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${APP_KEY}" "NoRepair" 1
  FileOpen $0 "$INSTDIR\FED.exe" r
  FileSeek $0 0 END $1
  FileClose $0
  IntOp $1 $1 / 1024
  WriteRegDWORD HKCU "${APP_KEY}" "EstimatedSize" $1
SectionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext current
FunctionEnd

Section "Uninstall"
  ; Keep preferences and any user-created files. Only remove our own payload.
  ClearErrors
  Delete "$INSTDIR\FED.exe"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "Close FED, then run the uninstaller again."
    SetErrorLevel 1
    Abort
  ${EndIf}
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\Uninstall FED.exe"
  RMDir "$INSTDIR"
  ReadRegStr $0 HKCU "${APP_KEY}" "InstallLocation"
  ${If} $0 == $INSTDIR
    Delete "$SMPROGRAMS\FED\FED.lnk"
    RMDir "$SMPROGRAMS\FED"
    DeleteRegKey HKCU "${APP_KEY}"
  ${EndIf}
SectionEnd
