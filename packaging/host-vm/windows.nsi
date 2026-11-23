Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
Name "DAInet public testnet desktop"
OutFile "${OUTPUT}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\DAInet"
SetCompressor zlib
ShowInstDetails show
!define MUI_WELCOMEPAGE_TITLE "Install DAInet for Windows"
!define MUI_WELCOMEPAGE_TEXT "This preview runs the signed DAInet desktop inside a private Debian virtual machine. Install 64-bit QEMU before opening DAInet. First launch needs Internet access, 4 GiB available memory and 12 GiB free disk space. The guest uses 3 GiB RAM and two virtual CPUs."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${IfNot} ${IsNativeAMD64}
    MessageBox MB_ICONSTOP "This preview requires x64 Windows."
    Abort
  ${EndIf}
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  File "/oname=DAInet.exe" "${LAUNCHER}"
  File "/oname=seed.iso" "${SEED}"
  File "/oname=README.txt" "README.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\DAInet.lnk" "$INSTDIR\DAInet.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\DAInetDesktopVM" "DisplayName" "DAInet public testnet desktop"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\DAInetDesktopVM" "DisplayVersion" "0.2.0-public40"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\DAInetDesktopVM" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\DAInet.lnk"
  Delete "$INSTDIR\DAInet.exe"
  Delete "$INSTDIR\seed.iso"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\DAInetDesktopVM"
SectionEnd
