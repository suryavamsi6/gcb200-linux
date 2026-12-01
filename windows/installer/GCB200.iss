#ifndef MyAppVersion
#define MyAppVersion "0.1.1"
#endif

#define MyAppName "GCB200"
#define MyAppExeName "gcb200-windows.exe"

[Setup]
AppId={{6D21DDF7-C8F8-4E1D-9EF7-47C9D590121F}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=Surya Vamsi
DefaultDirName={localappdata}\Programs\GCB200
DefaultGroupName=GCB200
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\target\installer
OutputBaseFilename=GCB200-Setup-{#MyAppVersion}
Compression=lzma
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName=GCB200 GPU bracket controller
CloseApplications=yes
RestartApplications=no

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "GCB200"; ValueData: """{app}\{#MyAppExeName}"""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\GCB200"; Flags: uninsdeletekey

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch GCB200"; Flags: nowait postinstall skipifsilent
