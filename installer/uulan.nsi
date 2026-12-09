; uulan setup for Windows (NSIS 3). Built by tools/package-windows.ps1:
;
;   makensis /INPUTCHARSET UTF8 /DVERSION=0.3.0 /DEXE=C:\abs\uulan.exe /DVDD=C:\abs\vdd /DOUTFILE=C:\abs\uulan-setup.exe installer\uulan.nsi
;
; VDD: the Virtual Display Driver package (installer/vdd.env), into $INSTDIR\vdd; --install-service
; installs it (the virtual monitor for a PC without one, client/src/host/vdisplay.rs).
;
; Installs to %ProgramFiles%\uulan (fixed: the service code expects the exe there, see
; client/src/host/service.rs). Running a newer setup over an installed copy is the update: it
; keeps the choices made last time (HKLM\Software\uulan) and the user's settings (%APPDATA%\uulan).
;
; The exe does the parts that need to know uulan (client/src/setup.rs):
;   --setup-stop            stops the service and every running uulan.exe; exit code 2 when a
;                           user's app was among them (started again at the end)
;   --launch-unelevated     starts the app as the signed-in user, not as this elevated setup
;   --install-service / --uninstall-service --quiet

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel admin

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef EXE
  !define EXE "..\dist\uulan.exe"
!endif
!ifndef OUTFILE
  !define OUTFILE "..\dist\uulan-setup.exe"
!endif
!define ICON "uulan.ico"
!define REGKEY "Software\uulan"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\uulan"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define FWRULE "uulan"

!include MUI2.nsh
!include LogicLib.nsh
!include Sections.nsh
!include x64.nsh
!include FileFunc.nsh

Name "uulan"
Caption "uulan ${VERSION} 安装"
UninstallCaption "卸载 uulan"
BrandingText "uulan ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$PROGRAMFILES64\uulan"
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "${VERSION}.0"
VIFileVersion "${VERSION}.0"

Var Relaunch   ; 1: a user's uulan was running before the update
Var Relaunched ; 1: it was started again

; ---- pages ------------------------------------------------------------------------------

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "安装 uulan ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "uulan 是局域网里用的远程桌面，Windows 和 macOS 可以互相控制。$\r$\n$\r$\n\
已经装过时，这一步就是更新：设置和上次的选择都会保留。$\r$\n$\r$\n\
安装时会关闭正在运行的 uulan，正在进行的远程会话会断开；原来开着的 uulan 装好后会自动重新启动。"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "运行 uulan"
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchApp
!define MUI_PAGE_CUSTOMFUNCTION_SHOW FinishShow
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"

VIAddVersionKey /LANG=${LANG_SIMPCHINESE} "ProductName" "uulan"
VIAddVersionKey /LANG=${LANG_SIMPCHINESE} "FileDescription" "uulan 安装程序"
VIAddVersionKey /LANG=${LANG_SIMPCHINESE} "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_SIMPCHINESE} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_SIMPCHINESE} "LegalCopyright" "MIT License"

; ---- sections ---------------------------------------------------------------------------

Section "uulan（必需）" SecMain
  SectionIn RO

  ; Stop everything that runs the old exe, using the new one (it knows --setup-stop).
  File "/oname=$PLUGINSDIR\uulan-new.exe" "${EXE}"
  DetailPrint "正在关闭正在运行的 uulan…"
  nsExec::ExecToLog '"$PLUGINSDIR\uulan-new.exe" --setup-stop'
  Pop $0
  ${If} $0 == 2
    StrCpy $Relaunch 1
  ${EndIf}

  SetOutPath "$INSTDIR"
  SetOverwrite try
  StrCpy $1 0
  copy:
    ClearErrors
    File "/oname=uulan.exe" "${EXE}"
    ${If} ${Errors}
      IntOp $1 $1 + 1
      ${If} $1 < 10
        DetailPrint "uulan.exe 还被占用，1 秒后重试…"
        Sleep 1000
        Goto copy
      ${EndIf}
      MessageBox MB_ICONSTOP "无法写入 $INSTDIR\uulan.exe（文件被占用）。$\r$\n关掉所有 uulan 窗口后重新运行安装程序。" /SD IDOK
      Abort
    ${EndIf}
  SetOverwrite on
  File "/oname=uulan.ico" "${ICON}"
!ifdef VDD
  SetOutPath "$INSTDIR\vdd"
  SetOverwrite try
  StrCpy $1 0
  copy_vdd:
    ClearErrors
    File "${VDD}\MttVDD.inf"
    File "${VDD}\MttVDD.dll"
    File "${VDD}\MttVDD.cat"
    ${If} ${Errors}
      IntOp $1 $1 + 1
      ${If} $1 < 10
        DetailPrint "虚拟显示器驱动文件还被占用，1 秒后重试…"
        Sleep 1000
        Goto copy_vdd
      ${EndIf}
      DetailPrint "虚拟显示器驱动文件仍被占用，保留现有驱动继续安装"
    ${EndIf}
  SetOverwrite on
  SetOutPath "$INSTDIR"
!endif
  WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section "锁屏和 UAC 支持（系统服务）" SecService
SectionEnd

Section "开机启动（托盘）" SecAutostart
SectionEnd

Section "桌面快捷方式" SecDesktop
SectionEnd

; Runs after the copy, with the choices above.
Section "-setup"
  ; The app listens for viewers; a firewall prompt never shows for the service, and the user may
  ; miss it for the app. Private and domain networks, like the prompt's default.
  nsExec::Exec 'netsh advfirewall firewall delete rule name="${FWRULE}"'
  Pop $0
  nsExec::Exec 'netsh advfirewall firewall add rule name="${FWRULE}" dir=in action=allow program="$INSTDIR\uulan.exe" enable=yes profile=private,domain'
  Pop $0

  ${If} ${SectionIsSelected} ${SecService}
    DetailPrint "正在安装系统服务…"
    nsExec::ExecToLog '"$INSTDIR\uulan.exe" --install-service --quiet'
    Pop $0
    ${If} $0 != 0
      MessageBox MB_ICONEXCLAMATION "系统服务没有装好（$0），锁屏和 UAC 弹窗暂时不能远程操作。$\r$\n\
详情见 C:\ProgramData\uulan\service.log；也可以稍后在 uulan 的「本机」页重试。" /SD IDOK
      WriteRegDWORD HKLM "${REGKEY}" "Service" 0
    ${Else}
      WriteRegDWORD HKLM "${REGKEY}" "Service" 1
    ${EndIf}
  ${Else}
    nsExec::Exec 'sc.exe query uulan'
    Pop $0
    ${If} $0 == 0
      DetailPrint "正在卸载系统服务…"
      nsExec::ExecToLog '"$INSTDIR\uulan.exe" --uninstall-service --quiet'
      Pop $0
    ${EndIf}
    WriteRegDWORD HKLM "${REGKEY}" "Service" 0
  ${EndIf}

  ${If} ${SectionIsSelected} ${SecAutostart}
    WriteRegStr HKLM "${RUNKEY}" "uulan" '"$INSTDIR\uulan.exe" --background'
    WriteRegDWORD HKLM "${REGKEY}" "Autostart" 1
  ${Else}
    DeleteRegValue HKLM "${RUNKEY}" "uulan"
    WriteRegDWORD HKLM "${REGKEY}" "Autostart" 0
  ${EndIf}

  SetShellVarContext all
  CreateShortcut "$SMPROGRAMS\uulan.lnk" "$INSTDIR\uulan.exe" "" "$INSTDIR\uulan.ico"
  ${If} ${SectionIsSelected} ${SecDesktop}
    CreateShortcut "$DESKTOP\uulan.lnk" "$INSTDIR\uulan.exe" "" "$INSTDIR\uulan.ico"
    WriteRegDWORD HKLM "${REGKEY}" "Desktop" 1
  ${Else}
    Delete "$DESKTOP\uulan.lnk"
    WriteRegDWORD HKLM "${REGKEY}" "Desktop" 0
  ${EndIf}
  WriteRegStr HKLM "${REGKEY}" "Version" "${VERSION}"

  WriteRegStr HKLM "${UNKEY}" "DisplayName" "uulan"
  WriteRegStr HKLM "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNKEY}" "Publisher" "uulan"
  WriteRegStr HKLM "${UNKEY}" "URLInfoAbout" "https://github.com/jizizr/uulan"
  WriteRegStr HKLM "${UNKEY}" "DisplayIcon" "$INSTDIR\uulan.ico"
  WriteRegStr HKLM "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "${UNKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K /G=0" $0 $1 $2
  WriteRegDWORD HKLM "${UNKEY}" "EstimatedSize" $0

  ${If} $Relaunch == 1
    DetailPrint "正在重新启动 uulan…"
    nsExec::Exec '"$INSTDIR\uulan.exe" --launch-unelevated --background'
    Pop $0
    ${If} $0 == 0
      StrCpy $Relaunched 1
    ${EndIf}
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "程序本体，装到 $INSTDIR。"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecService} "装成系统服务后，锁屏、登录界面、UAC 管理员授权弹窗和管理员窗口也能远程看到、远程操作；隐私屏可盖住输入法候选框，并附带虚拟显示器驱动（支持无显示器连接和熄屏）。"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAutostart} "登录 Windows 后在托盘里启动 uulan。"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "在桌面上放一个 uulan 快捷方式。"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ---- functions ----------------------------------------------------------------------------

; nsExec reads uulan.exe's output as the ANSI code page unless it is UTF-16LE: this asks
; uulan.exe for UTF-16LE (setup::log_line), so its Chinese lines in the details list read right.
!macro Utf16Log
  System::Call 'kernel32::SetEnvironmentVariable(t "UULAN_SETUP_LOG", t "utf16")'
!macroend

!macro Restore value section
  ClearErrors
  ReadRegDWORD $0 HKLM "${REGKEY}" "${value}"
  ${IfNot} ${Errors}
  ${AndIf} $0 == 0
    !insertmacro UnselectSection ${section}
  ${EndIf}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "uulan 只支持 64 位 Windows。" /SD IDOK
    Abort
  ${EndIf}
  SetRegView 64
  InitPluginsDir
  !insertmacro Utf16Log
  StrCpy $Relaunch 0
  StrCpy $Relaunched 0
  ; An update keeps what was chosen last time.
  !insertmacro Restore "Service" ${SecService}
  !insertmacro Restore "Autostart" ${SecAutostart}
  !insertmacro Restore "Desktop" ${SecDesktop}
FunctionEnd

; Already running again after the update: nothing to offer.
Function FinishShow
  ${If} $Relaunched == 1
    SendMessage $mui.FinishPage.Run ${BM_SETCHECK} ${BST_UNCHECKED} 0
    ShowWindow $mui.FinishPage.Run ${SW_HIDE}
  ${EndIf}
FunctionEnd

Function LaunchApp
  nsExec::Exec '"$INSTDIR\uulan.exe" --launch-unelevated'
  Pop $0
FunctionEnd

; ---- uninstaller --------------------------------------------------------------------------

Function un.onInit
  SetRegView 64
  !insertmacro Utf16Log
FunctionEnd

Section "Uninstall"
  nsExec::Exec 'sc.exe query uulan'
  Pop $0
  ${If} $0 == 0
    DetailPrint "正在卸载系统服务…"
    nsExec::ExecToLog '"$INSTDIR\uulan.exe" --uninstall-service --quiet'
    Pop $0
  ${EndIf}
  DetailPrint "正在关闭正在运行的 uulan…"
  nsExec::ExecToLog '"$INSTDIR\uulan.exe" --setup-stop'
  Pop $0
  nsExec::Exec 'netsh advfirewall firewall delete rule name="${FWRULE}"'
  Pop $0

  Delete /REBOOTOK "$INSTDIR\uulan.exe"
  Delete "$INSTDIR\uulan.ico"
  RMDir /r "$INSTDIR\vdd"
  Delete "$INSTDIR\uninstall.exe"
  RMDir /REBOOTOK "$INSTDIR"

  SetShellVarContext all
  Delete "$SMPROGRAMS\uulan.lnk"
  Delete "$DESKTOP\uulan.lnk"
  ; %ProgramData%\uulan: the service's logs and its copy of the host settings (with the
  ; password). The user's own settings in %APPDATA%\uulan stay.
  ${If} $APPDATA != ""
    RMDir /r "$APPDATA\uulan"
  ${EndIf}

  DeleteRegValue HKLM "${RUNKEY}" "uulan"
  DeleteRegKey HKLM "${UNKEY}"
  DeleteRegKey HKLM "${REGKEY}"
SectionEnd
