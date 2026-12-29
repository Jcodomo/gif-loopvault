; Gif Loopvault installer: per-user install, no admin rights needed.
; Data stays in %APPDATA%\Loopvault and Pictures\Loopvault, the names from before the rename.
#define AppVersion "0.7.0"
#define App "Gif Loopvault"

[Setup]
; Same AppId as Loopvault 0.5 and earlier, so this updates those installs.
AppId={{6B3A2F1E-9C4D-4E8B-A1F2-7D5C3B9E0A41}
AppName={#App}
AppVersion={#AppVersion}
AppPublisher={#App}
DefaultDirName={localappdata}\Programs\{#App}
DefaultGroupName={#App}
UsePreviousGroup=no
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Gif-Loopvault-Setup-{#AppVersion}
SetupIconFile=..\desktop\assets\loopvault.ico
UninstallDisplayName={#App}
UninstallDisplayIcon={app}\{#App}.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked
Name: "startup"; Description: "Start {#App} with Windows (in the tray)"

[InstallDelete]
; Left over from before the rename.
Type: files; Name: "{app}\Loopvault.exe"
Type: files; Name: "{autoprograms}\Loopvault\Loopvault.lnk"
Type: dirifempty; Name: "{autoprograms}\Loopvault"
Type: files; Name: "{autodesktop}\Loopvault.lnk"

[Files]
Source: "..\desktop\target\release\loopvault-desktop.exe"; DestDir: "{app}"; DestName: "{#App}.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#App}"; Filename: "{app}\{#App}.exe"
Name: "{autodesktop}\{#App}"; Filename: "{app}\{#App}.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Loopvault"; Flags: deletevalue
; Same value the app's own "Start with Windows" tray toggle uses.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#App}"; ValueData: """{app}\{#App}.exe"" --hidden"; Tasks: startup; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#App}.exe"; Description: "Open {#App} now"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM ""{#App}.exe"""; Flags: runhidden; RunOnceId: "StopLoopvault"
