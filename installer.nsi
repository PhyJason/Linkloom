; Build from Linkloom after cargo build --release and creating dist:
; makensis.exe /INPUTCHARSET UTF8 installer.nsi
Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
AllowSkipFiles off

!include "MUI2.nsh"
!include "x64.nsh"

!define PRODUCT "连屿 Linkloom"
!define VERSION "0.6.1"
!define APP_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Linkloom"
!define UNINSTALLER "Uninstall-Linkloom.exe"

Name "${PRODUCT}"
OutFile "dist\Linkloom-Setup-${VERSION}-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\Linkloom"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=2052 "ProductName" "${PRODUCT}"
VIAddVersionKey /LANG=2052 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "FileDescription" "${PRODUCT} 安装程序"
VIAddVersionKey /LANG=2052 "LegalCopyright" "Linkloom"

!define MUI_ICON "app.ico"
!define MUI_UNICON "app.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "安装 ${PRODUCT}"
!define MUI_WELCOMEPAGE_TEXT "在两台电脑上分别安装连屿，即可互传文件、跨屏使用键鼠，或经对方授权使用远程桌面。$\r$\n$\r$\n仅为当前用户安装，并在桌面和开始菜单创建快捷方式。安装程序不会改动网络或防火墙设置。$\r$\n$\r$\n如果正在更新，请先退出连屿，包括小组件。"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TEXT "安装完成。请从桌面或开始菜单打开连屿。$\r$\n$\r$\n使用说明见安装目录下的 README.md。"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!define MUI_UNFINISHPAGE_TEXT "连屿已卸载。个人设置和接收的文件已保留。"
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "此版本需要 64 位 Windows。" /SD IDOK
    Abort
  ${EndIf}
  SetShellVarContext current
  SetRegView 64
  ReadRegStr $0 HKCU "${APP_KEY}" "InstallLocation"
  StrCmp $0 "" +2
    StrCpy $INSTDIR $0
FunctionEnd

Section "连屿"
  ; Never adopt unrelated files or shortcuts on first install.
  ReadRegStr $0 HKCU "${APP_KEY}" "InstallLocation"
  StrCmp $0 "" first_install
  StrCmp $0 "$INSTDIR" install_files
  MessageBox MB_OK|MB_ICONSTOP "已安装在 $0。请使用原目录更新，或先卸载旧版本。" /SD IDOK
  Abort
first_install:
  IfFileExists "$INSTDIR\linkloom.exe" conflict
  IfFileExists "$INSTDIR\README.md" conflict
  IfFileExists "$INSTDIR\app.ico" conflict
  IfFileExists "$INSTDIR\${UNINSTALLER}" conflict
  IfFileExists "$SMPROGRAMS\${PRODUCT}.lnk" conflict
  IfFileExists "$DESKTOP\${PRODUCT}.lnk" conflict install_files
conflict:
  MessageBox MB_OK|MB_ICONSTOP "安装目录或快捷方式中已有同名文件。为避免覆盖，请检查并移走冲突文件后重试。" /SD IDOK
  Abort
install_files:
  SetOutPath "$INSTDIR"
  File "target\release\linkloom.exe"
  File "app.ico"
  File "README.md"
  WriteUninstaller "$INSTDIR\${UNINSTALLER}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\linkloom.exe" "" "$INSTDIR\app.ico"
  CreateShortcut "$DESKTOP\${PRODUCT}.lnk" "$INSTDIR\linkloom.exe" "" "$INSTDIR\app.ico"
  WriteRegStr HKCU "${APP_KEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${APP_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${APP_KEY}" "DisplayIcon" "$INSTDIR\app.ico"
  WriteRegStr HKCU "${APP_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${APP_KEY}" "UninstallString" '"$INSTDIR\${UNINSTALLER}"'
  WriteRegDWORD HKCU "${APP_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${APP_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  SetRegView 64
  ReadRegStr $0 HKCU "${APP_KEY}" "InstallLocation"
  StrCmp $0 "$INSTDIR" +3
    MessageBox MB_OK|MB_ICONSTOP "卸载路径与当前用户的安装记录不符，未删除任何文件。" /SD IDOK
    Abort
  Delete "$INSTDIR\linkloom.exe"
  IfFileExists "$INSTDIR\linkloom.exe" 0 +3
    MessageBox MB_OK|MB_ICONSTOP "无法删除连屿。请退出应用后重试。" /SD IDOK
    Abort
  Delete "$SMPROGRAMS\${PRODUCT}.lnk"
  Delete "$DESKTOP\${PRODUCT}.lnk"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\app.ico"
  Delete "$INSTDIR\${UNINSTALLER}"
  DeleteRegKey HKCU "${APP_KEY}"
  ; Non-recursive: a directory containing any user file remains untouched.
  RMDir "$INSTDIR"
SectionEnd
