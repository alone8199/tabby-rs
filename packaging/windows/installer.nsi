; Tabby RS — Windows installer (NSIS 3.x)
; Usage: makensis /DVERSION=0.3.0 /DBINPATH=<abs target\release> /DROOTDIR=<abs repo> installer.nsi
Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef BINPATH
  !define BINPATH "..\..\target\release"
!endif
!ifndef ROOTDIR
  !define ROOTDIR "..\.."
!endif
!ifndef OUTDIR
  !define OUTDIR "..\..\dist"
!endif

Name "Tabby RS"
OutFile "${OUTDIR}\tabby-rs-${VERSION}-windows-x86_64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Tabby RS"
InstallDirRegKey HKCU "Software\TabbyRS" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "${ROOTDIR}\packaging\icons\tabby-rs.ico"
!define MUI_UNICON "${ROOTDIR}\packaging\icons\tabby-rs.ico"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\tabby-rs.exe"
!define MUI_FINISHPAGE_SHORTCUT
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "Install Tabby RS" SecMain
  SetOutPath "$INSTDIR"
  File "${BINPATH}\tabby-rs.exe"
  File "${ROOTDIR}\README.md"
  File "${ROOTDIR}\LICENSE"

  CreateDirectory "$SMPROGRAMS\Tabby RS"
  CreateShortcut "$SMPROGRAMS\Tabby RS\Tabby RS.lnk" "$INSTDIR\tabby-rs.exe" "" "$INSTDIR\tabby-rs.exe" 0
  CreateShortcut "$SMPROGRAMS\Tabby RS\Uninstall Tabby RS.lnk" "$INSTDIR\uninstall.exe"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "Software\TabbyRS" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TabbyRS" "DisplayName" "Tabby RS"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TabbyRS" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TabbyRS" "Publisher" "alone8199"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TabbyRS" "DisplayIcon" "$INSTDIR\tabby-rs.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TabbyRS" "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TabbyRS" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TabbyRS" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\tabby-rs.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\Tabby RS\Tabby RS.lnk"
  Delete "$SMPROGRAMS\Tabby RS\Uninstall Tabby RS.lnk"
  RMDir "$SMPROGRAMS\Tabby RS"
  Delete "$DESKTOP\Tabby RS.lnk"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TabbyRS"
  DeleteRegKey HKCU "Software\TabbyRS"
SectionEnd