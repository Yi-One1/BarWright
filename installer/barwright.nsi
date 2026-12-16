; 栏匠 BarWright 的 NSIS 安装脚本（当前用户安装，免 UAC）。
;
; 由 build.ps1 调用：
;   makensis /V2 /INPUTCHARSET UTF8 /DVERSION=<x.y.z> /DSRCEXE=<exe> /DOUTDIR=<dir> installer\barwright.nsi
;
; 两个输出与更新的契约（自动更新靠它们，别改名）：
;   * 安装目录写 HKCU\Software\BarWright\InstallDir —— 程序据此判断自己是安装版；
;   * 程序文件名固定 barwright-app.exe；
;   * 安装包资产名由 build.ps1 统一为 栏匠BarWright_v<版本>_setup.exe。

Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

!ifndef VERSION
  !error "VERSION is required (/DVERSION=x.y.z)"
!endif
!ifndef SRCEXE
  !error "SRCEXE is required (/DSRCEXE=<path to barwright-app.exe>)"
!endif
!ifndef OUTDIR
  !define OUTDIR "."
!endif

!define APP_NAME "栏匠 BarWright"
; 桌面快捷方式名：中文名 + 英文名，中间不留空格（用户指定）。
!define SHORTCUT_NAME "栏匠BarWright"
!define APP_EXE "barwright-app.exe"
!define REG_KEY "Software\BarWright"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BarWright"
!define ICON "${__FILEDIR__}\..\resources\barwright.ico"

Name "${APP_NAME} v${VERSION}"
OutFile "${OUTDIR}\栏匠BarWright-v${VERSION}-x64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\BarWright"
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
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "运行 ${SHORTCUT_NAME}"
; 桌面快捷方式与「运行」放在同一页（完成页），默认勾选。
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "创建桌面快捷方式"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateDesktopShortcut
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Section "安装 ${APP_NAME}" SecInstall
  SectionIn RO
  ; 覆盖安装前先关闭正在运行的旧版本：exe 被占用时 File 写入会失败，
  ; 表现就是"更新失败/装完还是旧版"。
  nsExec::Exec '"$SYSDIR\taskkill.exe" /IM "${APP_EXE}" /T'
  Sleep 400
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM "${APP_EXE}" /T'
  Sleep 600

  SetOutPath "$INSTDIR"
  File /oname=${APP_EXE} "${SRCEXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; 自动更新的判据：InstallDir 与当前 exe 目录相同才算安装版。
  WriteRegStr HKCU "${REG_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${REG_KEY}" "Version" "${VERSION}"

  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "毅One"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "https://github.com/Yi-One1/BarWright"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}"

  ; 静默安装（自动更新）不显示完成页：保持用户原来的选择，
  ; 桌面快捷方式只在原本就存在时重建，不新增。
  ${If} ${Silent}
    ${If} ${FileExists} "$DESKTOP\${SHORTCUT_NAME}.lnk"
      CreateShortCut "$DESKTOP\${SHORTCUT_NAME}.lnk" "$INSTDIR\${APP_EXE}"
    ${EndIf}
  ${EndIf}
SectionEnd

; 完成页的「创建桌面快捷方式」复选框勾选时执行。
Function CreateDesktopShortcut
  CreateShortCut "$DESKTOP\${SHORTCUT_NAME}.lnk" "$INSTDIR\${APP_EXE}"
FunctionEnd

Section "Uninstall"
  ; 卸载前先结束正在运行的程序：exe 被占用时删除会静默失败，留下残留。
  ; 先尝试正常关闭，再强制结束，最后留一点时间给文件句柄释放。
  nsExec::Exec '"$SYSDIR\taskkill.exe" /IM "${APP_EXE}" /T'
  Sleep 400
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM "${APP_EXE}" /T'
  Sleep 800

  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"
  Delete "$DESKTOP\${SHORTCUT_NAME}.lnk"
  ; 自启动项一并清掉，否则卸载后还会尝试拉起一个不存在的程序。
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "BarWright"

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
  ; 通知归属身份生成的稳定图标（见 wb-shell::notify_identity）。
  Delete "$INSTDIR\notification-icon.png"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${REG_KEY}"
  ; 通知归属身份：应用身份注册项与 Windows 记下的通知设置。
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\Yi-One1.BarWright"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\Yi-One1.BarWright"
SectionEnd
