; The Windows installer: iscc /DVersion=0.2.0 setup\windows\installer.iss
; For the current user only, so it needs no administrator.
[Setup]
AppId={{6E0B2C5E-4B0F-4C39-9C1C-2F6E3F0C2016}
AppName=Battery manager
AppVersion={#Version}
AppPublisher=naqoyqatsi83
AppPublisherURL=https://github.com/naqoyqatsi83/battery-manager
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Battery manager
DisableProgramGroupPage=yes
DisableDirPage=auto
LicenseFile=..\..\LICENSE
SetupIconFile=..\..\app\icon.ico
UninstallDisplayIcon={app}\battery-manager.exe
OutputDir=..\..\dist
OutputBaseFilename=battery-manager-{#Version}-setup
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no

[Tasks]
Name: login; Description: "Record from every login on, also while the window is closed"
Name: desktop; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\..\target\release\battery-manager.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Battery manager"; Filename: "{app}\battery-manager.exe"
Name: "{userdesktop}\Battery manager"; Filename: "{app}\battery-manager.exe"; Tasks: desktop

[Run]
Filename: "{app}\battery-manager.exe"; Parameters: "--at-login"; Tasks: login; Flags: runhidden waituntilterminated
Filename: "{app}\battery-manager.exe"; Parameters: "--record"; Tasks: login; Flags: runhidden nowait
Filename: "{app}\battery-manager.exe"; Description: "{cm:LaunchProgram,Battery manager}"; Flags: nowait postinstall skipifsilent

; the history stays: it is in the user's data folder, not here
[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/f /im battery-manager.exe"; Flags: runhidden; RunOnceId: "Stop"
Filename: "{sys}\reg.exe"; Parameters: "delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v BatteryManagerRecorder /f"; Flags: runhidden; RunOnceId: "Login"

[Code]
// an update can't replace a program that is running
function PrepareToInstall(var NeedsRestart: Boolean): String;
var Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im battery-manager.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(500);
  Result := '';
end;
