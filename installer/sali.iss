; Inno Setup script for Sali. `build-setup.ps1` runs it. By hand, after `cargo build --release`:
;   ISCC.exe /DAppVersion=0.3.0 /DAppBuild=4 installer\sali.iss
; Output: dist\Sali-Setup-v<version>-build-<build>.exe
;
; Installs per user into %LOCALAPPDATA%\Programs (no administrator rights needed).

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef AppBuild
  #define AppBuild "0"
#endif

#define AppName "Sali"
#define AppExe "sali.exe"
#define AppMutexName "Local\ProjectSali"

[Setup]
; Never change AppId: Windows uses it to recognise upgrades of the same app.
AppId={{EA8A85F8-7C61-495A-B59E-26584101CE7E}
AppName={#AppName}
AppVersion={#AppVersion} (build {#AppBuild})
AppVerName={#AppName} {#AppVersion}
AppPublisher=Beez
VersionInfoVersion={#AppVersion}.{#AppBuild}
VersionInfoProductName={#AppName}
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Sali-Setup-v{#AppVersion}-build-{#AppBuild}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; The name from `is_first_instance` in src\windows.rs. Asking Sali's window to close only
; hides her, so Setup waits until she has quit.
AppMutex={#AppMutexName}
CloseApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
SetupAppRunningError=Sali is running.%n%nRight-click her icon next to the clock and choose Quit. Then click OK to continue, or Cancel to exit.
UninstallAppRunningError=Sali is running.%n%nRight-click her icon next to the clock and choose Quit. Then click OK to continue, or Cancel to exit.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; Sali adds this herself. It must not stay when she is removed.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#AppName}"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; Sali started this to update herself, so she comes back.
Filename: "{app}\{#AppExe}"; Flags: nowait; Check: IsUpdate

[UninstallDelete]
; The speech recogniser that Sali downloaded. Chats, notes and settings stay.
Type: filesandordirs; Name: "{localappdata}\Sali\whisper"

[Code]
var
  Installed: Boolean;

// `src\update.rs` starts Setup with /UPDATE=1.
function IsUpdate: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;

// Sali is still quitting at this moment. Give her time before Setup looks whether she runs.
function InitializeSetup: Boolean;
var
  Tries: Integer;
begin
  Tries := 0;
  while IsUpdate and CheckForMutexes('{#AppMutexName}') and (Tries < 150) do
  begin
    Sleep(200);
    Tries := Tries + 1;
  end;
  Result := True;
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step = ssPostInstall then
    Installed := True;
end;

// An update that fails must not leave the user without Sali.
procedure DeinitializeSetup;
var
  Code: Integer;
  Old: String;
begin
  Old := ExpandConstant('{param:OLD}');
  if IsUpdate and not Installed and FileExists(Old) then
    Exec(Old, '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

// Notes and chats can't be brought back, so they stay unless the user says otherwise.
// A silent uninstall keeps them. Received files in Downloads are never touched.
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Data: String;
begin
  Data := ExpandConstant('{localappdata}\Sali');
  if (Step = usPostUninstall) and DirExists(Data) then
    if SuppressibleMsgBox('Also delete your Sali notes, reminders, chats and settings?' + #13#10#13#10 +
      'They can''t be restored. Choose No to keep them for the next time you install Sali.',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(Data, True, True, True);
end;
