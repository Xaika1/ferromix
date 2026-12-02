Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
SetCompressorDictSize 64

!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef SRCDIR
  !define SRCDIR "FerroMix"
!endif
!ifndef OUTFILE
  !define OUTFILE "FerroMix-Setup-x64.exe"
!endif

!define APPNAME "FerroMix"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FerroMix"

Name "${APPNAME} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\FerroMix"
InstallDirRegKey HKCU "Software\FerroMix" "InstallDir"
RequestExecutionLevel user
BrandingText "FerroMix ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "FerroMix"
VIAddVersionKey "FileDescription" "FerroMix Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "FerroMix"

!define MUI_ICON "ferromix.ico"
!define MUI_UNICON "ferromix.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\bin\ferromix.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(RunText)"
!define MUI_LANGDLL_ALLLANGUAGES

!define MUI_LANGDLL_REGISTRY_ROOT HKCU
!define MUI_LANGDLL_REGISTRY_KEY "Software\FerroMix"
!define MUI_LANGDLL_REGISTRY_VALUENAME "InstallerLanguage"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"

LangString RunText ${LANG_GERMAN} "FerroMix starten"
LangString RunText ${LANG_ENGLISH} "Launch FerroMix"
LangString RunText ${LANG_RUSSIAN} "Запустить FerroMix"
LangString CheckLink ${LANG_GERMAN} "FerroMix Startprüfung (Protokoll)"
LangString CheckLink ${LANG_ENGLISH} "FerroMix launch check (log)"
LangString CheckLink ${LANG_RUSSIAN} "FerroMix — проверка запуска (журнал)"
LangString DepsLink ${LANG_GERMAN} "FerroMix Komponenten installieren"
LangString DepsLink ${LANG_ENGLISH} "FerroMix install components"
LangString DepsLink ${LANG_RUSSIAN} "FerroMix — установка компонентов"
LangString UninstLink ${LANG_GERMAN} "FerroMix deinstallieren"
LangString UninstLink ${LANG_ENGLISH} "Uninstall FerroMix"
LangString UninstLink ${LANG_RUSSIAN} "Удалить FerroMix"
LangString SecMainName ${LANG_GERMAN} "FerroMix (erforderlich)"
LangString SecMainName ${LANG_ENGLISH} "FerroMix (required)"
LangString SecMainName ${LANG_RUSSIAN} "FerroMix (обязательно)"
LangString SecDesktopName ${LANG_GERMAN} "Desktop-Verknüpfung"
LangString SecDesktopName ${LANG_ENGLISH} "Desktop shortcut"
LangString SecDesktopName ${LANG_RUSSIAN} "Ярлык на рабочем столе"

Function un.onInit
  !insertmacro MUI_UNGETLANGUAGE
FunctionEnd

Section "$(SecMainName)" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\bin"
  RMDir /r "$INSTDIR\lib"
  RMDir /r "$INSTDIR\libexec"
  RMDir /r "$INSTDIR\etc"
  RMDir /r "$INSTDIR\poppler"
  File /r "${SRCDIR}\*.*"
  File "ferromix.ico"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\FerroMix" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "FerroMix"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "FerroMix"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\ferromix.ico"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  CreateDirectory "$SMPROGRAMS\FerroMix"
  CreateShortcut "$SMPROGRAMS\FerroMix\FerroMix.lnk" "$INSTDIR\bin\ferromix.exe" "" "$INSTDIR\ferromix.ico"
  Delete "$SMPROGRAMS\FerroMix\Удалить FerroMix.lnk"
  CreateShortcut "$SMPROGRAMS\FerroMix\$(CheckLink).lnk" "$INSTDIR\FerroMix-check.cmd" "" "$INSTDIR\ferromix.ico"
  CreateShortcut "$SMPROGRAMS\FerroMix\$(DepsLink).lnk" "$INSTDIR\FerroMix-install-deps.cmd" "" "$INSTDIR\ferromix.ico"
  CreateShortcut "$SMPROGRAMS\FerroMix\$(UninstLink).lnk" "$INSTDIR\uninstall.exe"
SectionEnd

Section "$(SecDesktopName)" SecDesktop
  CreateShortcut "$DESKTOP\FerroMix.lnk" "$INSTDIR\bin\ferromix.exe" "" "$INSTDIR\ferromix.ico"
SectionEnd

Function .onInit
  !insertmacro MUI_LANGDLL_DISPLAY
  IfSilent 0 +3
  IfFileExists "$DESKTOP\FerroMix.lnk" +2 0
  SectionSetFlags ${SecDesktop} 0
FunctionEnd

Section "Uninstall"
  Delete "$DESKTOP\FerroMix.lnk"
  RMDir /r "$SMPROGRAMS\FerroMix"
  RMDir /r "$INSTDIR\bin"
  RMDir /r "$INSTDIR\lib"
  RMDir /r "$INSTDIR\libexec"
  RMDir /r "$INSTDIR\etc"
  RMDir /r "$INSTDIR\poppler"
  Delete "$INSTDIR\FerroMix.cmd"
  Delete "$INSTDIR\FerroMix-check.cmd"
  Delete "$INSTDIR\FerroMix-install-deps.cmd"
  Delete "$INSTDIR\check-launch.ps1"
  Delete "$INSTDIR\ferromix.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "Software\FerroMix"
SectionEnd
