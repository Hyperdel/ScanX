; ScanX — NSIS installer script (NSIS 3.08 or newer, Unicode).
;
; Built by .github/workflows/release.yml, or by hand after a Windows release build:
;
;   makensis /DAPP_VERSION=1.0.0 /DAPP_VERSION_4=1.0.0.0 packaging/windows/ScanX.nsi
;
; Output: dist/ScanX-Setup.exe (in the repository root)
; Input:  target/release/scanx.exe — override with /DSCANX_EXE=<path to scanx.exe>
;         (for example the cross-compiled target/x86_64-pc-windows-gnu/release/scanx.exe).
;
; NSIS runs on Windows, Linux and macOS, so the same script produces the installer
; everywhere, including on a Linux build machine. Relative paths resolve from this
; file's folder.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!define APP_NAME "ScanX"
!define APP_PUBLISHER "hyperdel"
!define APP_URL "https://github.com/hyperdel/ScanX"
!define APP_EXE "ScanX.exe"
; Native path separator of the machine makensis runs on. Do not replace this
; with a literal slash anywhere below: Windows NSIS only recognises backslashes
; in File/OutFile paths and reports "no files found" for anything else
; ("D:\repo/LICENSE" and "./LICENSE" both fail on Windows). NSIS defines
; NSIS_WIN32_MAKENSIS only when makensis.exe runs on Windows.
!ifdef NSIS_WIN32_MAKENSIS
  !define SEP "\"
!else
  !define SEP "/"
!endif

; Repository root, two levels above this script. It is relative because
; makensis always starts compiling in the script's folder (packaging/windows),
; whatever directory it was launched from. Build scripts may override it with
; an absolute path in the native style: /DROOT=C:\path\to\ScanX on Windows,
; /DROOT=/home/me/ScanX on Linux/macOS.
!ifndef ROOT
  !define ROOT "..${SEP}.."
!endif
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ScanX"

!ifndef APP_VERSION
  !define APP_VERSION "1.0.0"
!endif
; Four-part numeric version for the installer's version resource (X.X.X.X).
!ifndef APP_VERSION_4
  !define APP_VERSION_4 "1.0.0.0"
!endif
!ifndef SCANX_EXE
  !define SCANX_EXE "${ROOT}${SEP}target${SEP}release${SEP}scanx.exe"
!endif

!if /FileExists "${ROOT}${SEP}LICENSE"
!else
  !error "ScanX repository not found at ${ROOT} (LICENSE is missing). Pass /DROOT=<path to the ScanX repository>."
!endif

!if /FileExists "${SCANX_EXE}"
!else
  !error "ScanX.exe not found at ${SCANX_EXE}. Build it first (cargo build --release) or pass /DSCANX_EXE=<path>."
!endif

Name "${APP_NAME} ${APP_VERSION}"
Caption "${APP_NAME} ${APP_VERSION} Setup"
OutFile "${ROOT}${SEP}dist${SEP}ScanX-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "Software\${APP_NAME}" "InstallDir"
RequestExecutionLevel user
BrandingText "${APP_NAME} ${APP_VERSION}"
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "${APP_VERSION_4}"
VIFileVersion "${APP_VERSION_4}"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "FileDescription" "${APP_NAME} Setup"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "LegalCopyright" "Copyright (c) ${APP_PUBLISHER} - MIT License"
VIAddVersionKey "Comments" "${APP_URL}"

; ------------------------------------------------------------------ interface

!define MUI_ICON "${ROOT}${SEP}assets${SEP}brand${SEP}scanx.ico"
!define MUI_UNICON "${ROOT}${SEP}assets${SEP}brand${SEP}scanx.ico"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "Welcome to the ${APP_NAME} ${APP_VERSION} installer"
!define MUI_WELCOMEPAGE_TEXT "This wizard installs ${APP_NAME}, a universal downloader and reader for manga, comics, webtoons, graphic novels and BD.$\r$\n$\r$\nDouble-clicking ${APP_NAME} opens the desktop window directly, with no console window. The command line is available too: ScanX.exe --help.$\r$\n$\r$\nThe install is per-user: no administrator rights are needed. Click Next to continue."

!define MUI_DIRECTORYPAGE_TEXT_TOP "Choose the folder where ${APP_NAME} will be installed. The default is your personal Programs folder, so no administrator rights are needed."

!define MUI_FINISHPAGE_TITLE "${APP_NAME} is ready"
!define MUI_FINISHPAGE_TEXT "${APP_NAME} ${APP_VERSION} has been installed. Double-click the ${APP_NAME} shortcut whenever you want to open it."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Run ${APP_NAME} now"
!define MUI_FINISHPAGE_LINK "${APP_NAME} on GitHub"
!define MUI_FINISHPAGE_LINK_LOCATION "${APP_URL}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${ROOT}${SEP}LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; ------------------------------------------------------------------- sections

Section "ScanX (required)" SecMain
  SectionIn RO
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  ; The executable is built as a Windows GUI program: double-clicking it opens
  ; only the ScanX window. Start Menu and desktop shortcuts use its embedded icon.
  File "/oname=${APP_EXE}" "${SCANX_EXE}"
  File "/oname=LICENSE.txt" "${ROOT}${SEP}LICENSE"
  File "/oname=README.md" "${ROOT}${SEP}README.md"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Uninstall information for Settings > Apps > Installed apps (per-user).
  WriteRegStr HKCU "Software\${APP_NAME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLUpdateInfo" "${APP_URL}/releases/latest"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" $0
SectionEnd

Section "Start Menu shortcuts" SecStartMenu
  SetShellVarContext current
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0 SW_SHOWNORMAL "" "Universal comic, manga and webtoon downloader and reader"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\Uninstall.exe" 0
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME} on GitHub.lnk" "${APP_URL}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

Section "Desktop shortcut" SecDesktop
  SetShellVarContext current
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0 SW_SHOWNORMAL "" "Universal comic, manga and webtoon downloader and reader"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "The ${APP_NAME} executable, license, README and uninstaller."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} "Shortcuts in the Start Menu: ${APP_NAME}, Uninstall ${APP_NAME} and ${APP_NAME} on GitHub."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "A ${APP_NAME} shortcut on the desktop, with the ${APP_NAME} icon."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ------------------------------------------------------------------ uninstall

Section "Uninstall"
  SetShellVarContext current
  ; Shortcuts and Start Menu folder.
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME} on GitHub.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"
  ; Program files. RMDir only removes the folder when nothing else is in it.
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  ; Registry entries (never touches the user's downloads).
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\${APP_NAME}"
SectionEnd
