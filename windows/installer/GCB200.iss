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
DefaultDirName={autopf}\GCB200
UsePreviousAppDir=no
DefaultGroupName=GCB200
DisableProgramGroupPage=yes
PrivilegesRequired=admin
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
Source: "..\vendor\PawnIO_setup.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall
Source: "..\vendor\PawnIO-COPYING"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{userprograms}\GCB200.lnk"

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "GCB200"; Flags: uninsdeletevalue deletevalue
Root: HKCU; Subkey: "Software\GCB200"; Flags: uninsdeletekey

[Run]
Filename: "{tmp}\PawnIO_setup.exe"; Parameters: "-install -silent"; Description: "Install PawnIO hardware access driver"; StatusMsg: "Installing PawnIO hardware access driver..."; Flags: runhidden waituntilterminated; Check: not PawnIOInstalled
Filename: "{app}\{#MyAppExeName}"; Parameters: "--register-startup-only"; StatusMsg: "Registering GCB200 to start at login..."; Flags: runhidden waituntilterminated
Filename: "{app}\{#MyAppExeName}"; Description: "Launch GCB200"; Flags: nowait postinstall skipifsilent runascurrentuser

[UninstallRun]
Filename: "schtasks.exe"; Parameters: "/Delete /TN GCB200 /F"; Flags: runhidden; RunOnceId: "RemoveGCB200Task"

[Code]
function PawnIOInstalled: Boolean;
begin
  Result := RegKeyExists(HKLM, 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO') and
    RegKeyExists(HKLM, 'SYSTEM\CurrentControlSet\Services\PawnIO');
end;
