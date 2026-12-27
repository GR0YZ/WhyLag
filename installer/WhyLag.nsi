; Compile from the repository root with makensis -NOCD.
Target amd64-unicode
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "WinVer.nsh"

!ifndef VERSION
  !error "Specify -DVERSION=x.y.z"
!endif
; Keep the previous uninstall key so existing installations upgrade in place.
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\Groyz-soft.WhyLag"
!define APPDIR "$LOCALAPPDATA\Programs\WhyLag"
Name "WhyLag"
Caption "Установка WhyLag ${VERSION}"
OutFile "WhyLag-Setup.exe"
InstallDir "${APPDIR}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "WhyLag"
VIAddVersionKey "FileDescription" "Установщик WhyLag для Windows x64"
VIAddVersionKey "CompanyName" "GR0YZ"
VIAddVersionKey "LegalCopyright" "GR0YZ"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}.0"
BrandingText "WhyLag ${VERSION}  /  Windows x64"
!define MUI_ICON "whylag.ico"
!define MUI_UNICON "whylag.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "installer/sidebar.bmp"
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_PAGE_HEADER_TEXT "Установка WhyLag ${VERSION}"
!define MUI_PAGE_HEADER_SUBTEXT "Только для вашей учётной записи Windows."
!define MUI_COMPONENTSPAGE_TEXT_TOP "Программа будет установлена в папку $INSTDIR"
!define MUI_COMPONENTSPAGE_TEXT_COMPLIST "Выберите компоненты"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "WhyLag установлен"
!define MUI_FINISHPAGE_TEXT "Запустите WhyLag перед игрой или работой. При задержке нажмите Ctrl+Alt+F8, чтобы отметить момент в журнале."
!define MUI_FINISHPAGE_RUN "$INSTDIR\WhyLag.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Запустить WhyLag"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

!macro CheckClosed
  FindWindow $0 "WhyLag.Main"
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONEXCLAMATION "Закройте WhyLag, включая окно в трее, и повторите попытку." /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
!macroend

Function .onInit
  SetShellVarContext current
  SetRegView 64
  StrCpy $INSTDIR "${APPDIR}"
  ${Unless} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "Для WhyLag нужна Windows 10 или новее." /SD IDOK
    Abort
  ${EndUnless}
  !insertmacro CheckClosed
FunctionEnd

Section "WhyLag и ярлык в меню «Пуск»"
  SectionIn RO
  !insertmacro CheckClosed
  SetOutPath "$INSTDIR"
  File "WhyLag.exe"
  ClearErrors
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${ARP}" "DisplayName" "WhyLag"
  WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${ARP}" "Publisher" "GR0YZ"
  WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ARP}" "DisplayIcon" "$INSTDIR\WhyLag.exe,0"
  WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${ARP}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${ARP}" "NoModify" 1
  WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
  CreateShortcut "$SMPROGRAMS\WhyLag.lnk" "$INSTDIR\WhyLag.exe" "" "$INSTDIR\WhyLag.exe" 0
  ${If} ${Errors}
    Abort "Не удалось завершить установку. Проверьте права на запись."
  ${EndIf}
SectionEnd

Section "Создать ярлык на рабочем столе"
  ClearErrors
  CreateShortcut "$DESKTOP\WhyLag.lnk" "$INSTDIR\WhyLag.exe" "" "$INSTDIR\WhyLag.exe" 0
  ${If} ${Errors}
    Abort "Не удалось создать ярлык. WhyLag можно открыть через меню «Пуск»."
  ${EndIf}
  WriteRegDWORD HKCU "${ARP}" "DesktopShortcut" 1
SectionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64
  StrCpy $INSTDIR "${APPDIR}"
  !insertmacro CheckClosed
FunctionEnd

Section "Uninstall"
  !insertmacro CheckClosed
  ClearErrors
  Delete "$INSTDIR\WhyLag.exe"
  ${If} ${Errors}
    Abort "Не удалось удалить WhyLag.exe. Закройте программу и повторите попытку."
  ${EndIf}
  ReadRegDWORD $0 HKCU "${ARP}" "DesktopShortcut"
  ${If} $0 == 1
    Delete "$DESKTOP\WhyLag.lnk"
  ${EndIf}
  Delete "$SMPROGRAMS\WhyLag.lnk"
  DeleteRegKey HKCU "${ARP}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
