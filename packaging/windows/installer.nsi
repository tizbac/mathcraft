; MathCraft Windows installer (NSIS, per-user install)
Unicode true
!include "MUI2.nsh"

!ifndef VERSION
!define VERSION "0.0.0"
!endif
!ifndef SRCDIR
!define SRCDIR "."
!endif
!ifndef OUTFILE
!define OUTFILE "mathcraft-setup.exe"
!endif
!ifdef ICON
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!endif

Name "MathCraft ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\MathCraft"
InstallDirRegKey HKCU "Software\MathCraft" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUninstDetails show

!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Italian"
!insertmacro MUI_LANGUAGE "English"

Section "MathCraft" SEC_APP
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${SRCDIR}\mathcraft.exe"
  File "${SRCDIR}\mathcraft-cas.exe"
  File "${SRCDIR}\README.md"
  File "${SRCDIR}\LICENSE"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "Software\MathCraft" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MathCraft" "DisplayName" "MathCraft ${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MathCraft" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MathCraft" "Publisher" "Tiziano Bacocco"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MathCraft" "DisplayIcon" "$INSTDIR\mathcraft.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MathCraft" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MathCraft" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MathCraft" "NoRepair" 1

  CreateDirectory "$SMPROGRAMS\MathCraft"
  CreateShortcut "$SMPROGRAMS\MathCraft\MathCraft.lnk" "$INSTDIR\mathcraft.exe"
  CreateShortcut "$SMPROGRAMS\MathCraft\Disinstalla MathCraft.lnk" "$INSTDIR\uninstall.exe"
  CreateShortcut "$DESKTOP\MathCraft.lnk" "$INSTDIR\mathcraft.exe"

  WriteRegStr HKCU "Software\Classes\.mthc" "" "MathCraft.Notebook"
  WriteRegStr HKCU "Software\Classes\MathCraft.Notebook" "" "Notebook MathCraft"
  WriteRegStr HKCU "Software\Classes\MathCraft.Notebook\DefaultIcon" "" "$INSTDIR\mathcraft.exe,0"
  WriteRegStr HKCU "Software\Classes\MathCraft.Notebook\shell\open\command" "" '"$INSTDIR\mathcraft.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\Applications\mathcraft.exe\SupportedTypes" ".mthc" ""
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$DESKTOP\MathCraft.lnk"
  Delete "$SMPROGRAMS\MathCraft\MathCraft.lnk"
  Delete "$SMPROGRAMS\MathCraft\Disinstalla MathCraft.lnk"
  RMDir "$SMPROGRAMS\MathCraft"
  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MathCraft"
  DeleteRegKey HKCU "Software\MathCraft"
  DeleteRegKey HKCU "Software\Classes\MathCraft.Notebook"
  DeleteRegKey HKCU "Software\Classes\Applications\mathcraft.exe"
  ReadRegStr $0 HKCU "Software\Classes\.mthc" ""
  StrCmp $0 "MathCraft.Notebook" 0 +2
    DeleteRegKey HKCU "Software\Classes\.mthc"
SectionEnd
