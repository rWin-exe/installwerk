; A script with everything that people usually do with Inno Setup.
#define Name "Acme Notes"
#define Version "1.4.2"
#define Exe "Notes.exe"
#define Key StringChange(Name, " ", "") + ".Document"
#ifndef Channel
  #define Channel "stable"
#endif

[Setup]
AppId={{8C1B2E1A-6C7D-4E52-9A43-6B1E4D2F7A10}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher=Acme
AppPublisherURL=https://acme.example/
AppSupportURL=https://acme.example/help
AppCopyright=(C) Acme
DefaultDirName={autopf}\{#Name}
DefaultGroupName={#Name}
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
LicenseFile=licence.txt
SetupIconFile=notes.ico
UninstallDisplayIcon={app}\{#Exe}
OutputDir=finished
OutputBaseFilename=notes-{#Version}-{#Channel}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern dark
WizardImageFile=side.bmp
SignTool=acme

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "german"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
english.Manual=Manual
german.Manual=Handbuch
AddToPath=Add %1 to the search path
german.AddToPath=%1 in den Suchpfad aufnehmen

[Types]
Name: "full"; Description: "Everything"
Name: "small"; Description: "Only the program"
Name: "custom"; Description: "My own choice"; Flags: iscustom

[Components]
Name: "main"; Description: "{#Name}"; Types: full small custom; Flags: fixed
Name: "manual"; Description: "{cm:Manual}"; Types: full
Name: "samples"; Description: "Examples"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "quicklaunchicon"; Description: "{cm:CreateQuickLaunchIcon}"; Flags: unchecked; OnlyBelowVersion: 6.1
Name: "associate"; Description: "Open .&note files with {#Name}"
Name: "path"; Description: "{cm:AddToPath,{#Name}}"; Flags: unchecked

[Files]
Source: "dist\{#Exe}"; DestDir: "{app}"; Components: main; Flags: ignoreversion
Source: "dist\*"; DestDir: "{app}"; Excludes: "*.pdb,\logs"; Components: main; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "manual\*.pdf"; DestDir: "{app}\manual"; Components: manual
Source: "samples\*"; DestDir: "{app}\samples"; Components: samples; Flags: recursesubdirs
Source: "defaults\settings.ini"; DestDir: "{app}"; Flags: onlyifdoesntexist uninsneveruninstall
Source: "extra\shell.dll"; DestDir: "{app}"; Flags: regserver
Source: "licence.txt"; DestDir: "{app}"; DestName: "LICENCE"; Flags: isreadme
Source: "redist\vc_redist.x64.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall
Source: "redist\driver.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall
Source: "helper.dll"; Flags: dontcopy
Source: "acme.ttf"; DestDir: "{autofonts}"; FontInstall: "Acme"; Flags: uninsneveruninstall

[Dirs]
Name: "{app}\cache"; Permissions: users-modify

[Icons]
Name: "{group}\{#Name}"; Filename: "{app}\{#Exe}"
Name: "{group}\{cm:Manual}"; Filename: "{app}\manual\notes.pdf"; Components: manual
Name: "{group}\{cm:UninstallProgram,{#Name}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Exe}"; Tasks: desktopicon
Name: "{userappdata}\Microsoft\Internet Explorer\Quick Launch\{#Name}"; Filename: "{app}\{#Exe}"; Tasks: quicklaunchicon
Name: "{group}\Acme"; Filename: "https://acme.example/"

[Registry]
Root: HKA; Subkey: "Software\Classes\.note"; ValueType: string; ValueName: ""; ValueData: "{#Key}"; Flags: uninsdeletevalue; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.note"; ValueType: string; ValueName: "Content Type"; ValueData: "application/x-acme-note"; Tasks: associate
Root: HKA; Subkey: "Software\Classes\{#Key}"; ValueType: string; ValueName: ""; ValueData: "Acme note"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Classes\{#Key}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#Exe},0"; Tasks: associate
Root: HKA; Subkey: "Software\Classes\{#Key}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#Exe}"" ""%1"""; Tasks: associate
Root: HKCR; Subkey: "acme-notes"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCR; Subkey: "acme-notes\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""
Root: HKLM; Subkey: "Software\Acme\Notes"; ValueType: string; ValueName: "Folder"; ValueData: "{app}"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Acme\Notes"; ValueType: dword; ValueName: "Channel"; ValueData: "$1F"
Root: HKLM; Subkey: "Software\Acme\Notes"; ValueType: multisz; ValueName: "Formats"; ValueData: "note{break}txt"
Root: HKLM; Subkey: "Software\Acme\Notes"; ValueType: binary; ValueName: "Stamp"; ValueData: "00 ff"
Root: HKLM32; Subkey: "Software\Acme\Notes"; ValueType: string; ValueName: "Old"; ValueData: "yes"
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "AcmeNotes"; ValueData: """{app}\{#Exe}"" --hidden"
Root: HKLM; Subkey: "SYSTEM\CurrentControlSet\Control\Session Manager\Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: path
Root: HKLM; Subkey: "SYSTEM\CurrentControlSet\Control\Session Manager\Environment"; ValueType: string; ValueName: "ACME_HOME"; ValueData: "{app}"

[Run]
Filename: "{tmp}\vc_redist.x64.exe"; Parameters: "/install /quiet /norestart"; Check: NeedsRuntime
Filename: "{tmp}\driver.exe"; Parameters: "/S"
Filename: "{sys}\sc.exe"; Parameters: "create AcmeSync binPath= ""\""{app}\Sync.exe\"" --service"" start= auto DisplayName= ""Acme Sync"""; Flags: runhidden
Filename: "{sys}\sc.exe"; Parameters: "description AcmeSync ""Keeps notes on all computers the same"""; Flags: runhidden
Filename: "{sys}\sc.exe"; Parameters: "start AcmeSync"; Flags: runhidden
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall add rule name=""{#Name}"" dir=in action=allow program=""{app}\Sync.exe"""; Flags: runhidden
Filename: "{app}\{#Exe}"; Parameters: "--index ""{autoappdata}\Acme"""; StatusMsg: "Preparing ..."
Filename: "{app}\Tray.exe"; Flags: nowait
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""{#Name}"""; RunOnceId: "Firewall"; Flags: runhidden
Filename: "{sys}\sc.exe"; Parameters: "stop AcmeSync"; RunOnceId: "Stop"
Filename: "{sys}\sc.exe"; Parameters: "delete AcmeSync"; RunOnceId: "Delete"
Filename: "{app}\Tray.exe"; Parameters: "--quit"; RunOnceId: "Tray"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\cache"

[Code]
function NeedsRuntime: Boolean;
begin
  Result := not FileExists(ExpandConstant('{sys}\vcruntime140.dll'));
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
end;
