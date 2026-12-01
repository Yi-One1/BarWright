; 随影 ShadeBar 的 NSIS 安装脚本（当前用户安装，免 UAC）。
;
; 由 build.ps1 调用：
;   makensis /V2 /INPUTCHARSET UTF8 /DVERSION=<x.y.z> /DSRCEXE=<exe> /DOUTDIR=<dir> installer\shadebar.nsi
;
; 两个输出与更新的契约（自动更新靠它们，别改名）：
;   * 安装目录写 HKCU\Software\ShadeBar\InstallDir —— 程序据此判断自己是安装版；
;   * 程序文件名固定 shadebar-app.exe；
;   * 安装包资产名由 build.ps1 统一为 随影ShadeBar_v<版本>_setup.exe。
;
; 与 barwright.nsi 的差异只有产品名、注册表子键、程序文件名与安装目录；
; 其余结构保持一致，便于两产品对照维护。

Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

!ifndef VERSION
  !error "VERSION is required (/DVERSION=x.y.z)"
!endif
!ifndef SRCEXE
  !error "SRCEXE is required (/DSRCEXE=<path to shadebar-app.exe>)"
!endif
!ifndef OUTDIR
  !define OUTDIR "."
!endif

!define APP_NAME "随影 ShadeBar"
!define APP_EXE "shadebar-app.exe"
!define REG_KEY "Software\ShadeBar"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ShadeBar"
!define ICON "${__FILEDIR__}\..\resources\barwright.ico"

Name "${APP_NAME} v${VERSION}"
OutFile "${OUTDIR}\随影ShadeBar_v${VERSION}_setup.exe"
InstallDir "$LOCALAPPDATA\Programs\ShadeBar"
; 升级时沿用上一次的安装目录（静默安装 /S 不会弹目录页）。
InstallDirRegKey HKCU "${REG_KEY}" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 16
Icon "${ICON}"
UninstallIcon "${ICON}"
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "FileDescription" "${APP_NAME} 安装程序"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT"

!define MUI_ABORTWARNING
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Section "Install"
  SetOutPath "$INSTDIR"
  File /oname=${APP_EXE} "${SRCEXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; 自动更新的判据：InstallDir 与当前 exe 目录相同才算安装版。
  WriteRegStr HKCU "${REG_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${REG_KEY}" "Version" "${VERSION}"

  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Yi-One1"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "https://github.com/Yi-One1/BarWright"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}"
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  Delete "$INSTDIR\uninstall.exe"
  Delete "$INSTDIR\${APP_EXE}"
  ; 数据目录默认就是安装目录：配置、日志、载荷都在这里，卸载时一并清掉。
  ; 用户若把数据目录改到别处，Uninstall 不碰那个目录。
  Delete "$INSTDIR\config.json"
  Delete "$INSTDIR\config.json.bak"
  Delete "$INSTDIR\config.json.tmp"
  Delete "$INSTDIR\config-export.json"
  Delete "$INSTDIR\glom-unmerge.state"
  Delete "$INSTDIR\*.log"
  Delete "$INSTDIR\ShadeBarTap_*.dll"
  Delete "$INSTDIR\.wb-write-probe-*"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${REG_KEY}"
SectionEnd
