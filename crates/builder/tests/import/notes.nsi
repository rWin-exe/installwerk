; A script with everything that people usually do with NSIS.
Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!define NAME "Acme Notes"
!searchparse /file "version.h" '#define VERSION "' VERSION '"'
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\AcmeNotes"

Name "${NAME} ${VERSION}"
OutFile "finished\notes-${VERSION}-setup.exe"
InstallDir "$PROGRAMFILES64\${NAME}"
InstallDirRegKey HKLM "Software\Acme\Notes" "Folder"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "LegalCopyright" "(C) Acme"

!define MUI_ICON "notes.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Notes.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "licence.txt"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
Page custom AskForName
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "German"

LangString Manual ${LANG_ENGLISH} "Manual"
LangString Manual ${LANG_GERMAN} "Handbuch"
LangString AboutManual ${LANG_ENGLISH} "All functions explained."
LangString AboutManual ${LANG_GERMAN} "Alle Funktionen erklärt."

!macro Associate EXTENSION CLASS TEXT
  WriteRegStr HKCR ".${EXTENSION}" "" "${CLASS}"
  WriteRegStr HKCR "${CLASS}" "" "${TEXT}"
  WriteRegStr HKCR "${CLASS}\DefaultIcon" "" "$INSTDIR\Notes.exe,0"
  WriteRegStr HKCR "${CLASS}\shell\open\command" "" '"$INSTDIR\Notes.exe" "%1"'
!macroend

Section "!${NAME}" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  File /r /x "*.pdb" /x "logs" "dist\*"
  File "extra\shell.dll"
  File "/oname=LICENCE" "licence.txt"
  SetOverwrite off
  File "defaults\settings.ini"
  SetOverwrite on
  ${If} ${RunningX64}
    File "extra\x64.dll"
  ${Else}
    File "extra\x86.dll"
  ${EndIf}
  IfFileExists "$INSTDIR\old.ini" 0 +2
    File "extra\convert.txt"

  RegDLL "$INSTDIR\shell.dll"
  !insertmacro Associate "note" "Acme.Note" "Acme note"
  WriteRegStr HKLM "Software\Acme\Notes" "Folder" "$INSTDIR"
  WriteRegDWORD HKLM "Software\Acme\Notes" "Channel" 0x1F
  WriteRegBin HKLM "Software\Acme\Notes" "Stamp" "00ff"
  WriteRegStr HKLM "${UNINSTALL}" "DisplayName" "${NAME}"
  WriteRegStr HKLM "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINSTALL}" "DisplayIcon" "$INSTDIR\Notes.exe"
  WriteRegStr HKLM "${UNINSTALL}" "Publisher" "Acme"
  WriteRegStr HKLM "${UNINSTALL}" "URLInfoAbout" "https://acme.example/"
  WriteRegStr HKLM "${UNINSTALL}" "HelpLink" "https://acme.example/help"
  WriteRegStr HKLM "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteUninstaller "$INSTDIR\uninstall.exe"

  SetOutPath "$PLUGINSDIR"
  File "redist\vc_redist.x64.exe"
  File "redist\driver.exe"
  ExecWait '"$PLUGINSDIR\vc_redist.x64.exe" /install /quiet /norestart' $0
  ExecWait '"$PLUGINSDIR\driver.exe" /S'
  nsExec::ExecToLog '"$SYSDIR\sc.exe" create AcmeSync binPath= "\"$INSTDIR\Sync.exe\" --service" start= auto'
  nsExec::ExecToLog 'sc start AcmeSync'
  Call Prepare
  Exec '"$INSTDIR\Tray.exe"'
SectionEnd

Section /o "$(Manual)" SecManual
  SetOutPath "$INSTDIR\manual"
  File "manual\*.pdf"
  CreateShortcut "$SMPROGRAMS\${NAME}\$(Manual).lnk" "$INSTDIR\manual\notes.pdf"
SectionEnd

Section "Icon on the desktop" SecDesktop
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\Notes.exe"
SectionEnd

Section "-Shortcuts"
  CreateDirectory "$SMPROGRAMS\${NAME}"
  CreateShortcut "$SMPROGRAMS\${NAME}\${NAME}.lnk" "$INSTDIR\Notes.exe" "" "$INSTDIR\Notes.exe" 0
  CreateShortcut "$SMPROGRAMS\${NAME}\Uninstall.lnk" "$INSTDIR\uninstall.exe"
  WriteINIStr "$SMPROGRAMS\${NAME}\Website.url" "InternetShortcut" "URL" "https://acme.example/"
  EnVar::AddValue "PATH" "$INSTDIR"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecManual} $(AboutManual)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInit
  SetRegView 64
  !insertmacro MUI_LANGDLL_DISPLAY
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK "Windows is too old"
    Abort
  ${EndIf}
FunctionEnd

Function Prepare
  ExecWait '"$INSTDIR\Notes.exe" --index "$INSTDIR\data"'
FunctionEnd

Function AskForName
  nsDialogs::Create 1018
FunctionEnd

Section "Uninstall"
  ExecWait '"$INSTDIR\Notes.exe" --forget'
  nsExec::ExecToLog 'sc stop AcmeSync'
  nsExec::ExecToLog 'sc delete AcmeSync'
  Delete "$INSTDIR\Notes.exe"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$DESKTOP\${NAME}.lnk"
  RMDir /r "$SMPROGRAMS\${NAME}"
  RMDir "$INSTDIR"
  MessageBox MB_YESNO "Delete your notes as well?" IDNO +2
    RMDir /r "$APPDATA\Acme"
  DeleteRegKey HKLM "Software\Acme\Notes"
  DeleteRegKey HKLM "${UNINSTALL}"
SectionEnd
