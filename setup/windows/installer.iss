; The Windows installer: iscc /DVersion=0.2.0 setup\windows\installer.iss
; For the current user only, so it needs no administrator. Only the driver for the charger's cable does, if it is missing.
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
Name: driver; Description: "Install the driver for the charger's USB cable, from Windows Update (asks for an administrator)"; Check: DriverMissing
Name: login; Description: "Record from every login on, also while the window is closed"
Name: desktop; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\..\target\release\battery-manager.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Battery manager"; Filename: "{app}\battery-manager.exe"
Name: "{userdesktop}\Battery manager"; Filename: "{app}\battery-manager.exe"; Tasks: desktop

[Run]
; if it fails, the window says so and offers it again
Filename: "{app}\battery-manager.exe"; Parameters: "--driver"; StatusMsg: "Windows Update is installing the driver for the charger's USB cable. This can take a few minutes ..."; Tasks: driver; Flags: runhidden waituntilterminated
Filename: "{app}\battery-manager.exe"; Parameters: "--at-login"; Tasks: login; Flags: runhidden waituntilterminated
Filename: "{app}\battery-manager.exe"; Parameters: "--record"; Tasks: login; Flags: runhidden nowait
Filename: "{app}\battery-manager.exe"; Description: "{cm:LaunchProgram,Battery manager}"; Flags: nowait postinstall skipifsilent

; the history stays: it is in the user's data folder, not here
[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/f /im battery-manager.exe"; Flags: runhidden; RunOnceId: "Stop"
Filename: "{sys}\reg.exe"; Parameters: "delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v BatteryManagerRecorder /f"; Flags: runhidden; RunOnceId: "Login"

[Code]
// Was the cable plugged in, and has Windows no driver for it? If it is not there any more, the program does nothing.
// Never without a window: nobody would expect the question for an administrator.
function DriverMissing: Boolean;
var Key: String; Names: TArrayOfString; I: Integer;
begin
  Result := False;
  if WizardSilent then Exit;
  Key := 'SYSTEM\CurrentControlSet\Enum\USB\VID_10C4&PID_EA60';
  if RegGetSubkeyNames(HKLM, Key, Names) then
    for I := 0 to GetArrayLength(Names) - 1 do
      if not RegValueExists(HKLM, Key + '\' + Names[I], 'Service') then Result := True;
end;

// an update can't replace a program that is running
function PrepareToInstall(var NeedsRestart: Boolean): String;
var Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im battery-manager.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(500);
  Result := '';
end;
