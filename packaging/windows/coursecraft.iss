#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef OutputName
  #define OutputName "CourseCraft-setup"
#endif
#ifndef RepoRoot
  #define RepoRoot "..\.."
#endif
#ifndef OutputDir
  #define OutputDir RepoRoot + "\dist"
#endif
; Which Windows the installer is for: x64compatible (the default, also Windows on Arm
; through its x64 emulation) or arm64 (the native Arm build; pass /DInstallArch=arm64).
#ifndef InstallArch
  #define InstallArch "x64compatible"
#endif
#ifndef SourceExe
  #define SourceExe RepoRoot + "\target\release\coursecraft.exe"
#endif

[Setup]
AppId={{7B6E3A4C-5F1A-4D8E-9C2B-8A1F3E5D7C90}
AppName=CourseCraft
AppVersion={#AppVersion}
AppVerName=CourseCraft {#AppVersion}
AppPublisher=CourseCraft
DefaultDirName={localappdata}\Programs\CourseCraft
DefaultGroupName=CourseCraft
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ChangesAssociations=yes
; The tools for AI assistants (coursecraft.exe mcp) have no window, and Windows closes such a
; program only by force. PrepareToInstall below closes every copy first; this is for one that an
; assistant starts again in the meantime.
CloseApplications=force
RestartApplications=no
OutputDir={#OutputDir}
OutputBaseFilename={#OutputName}
SetupIconFile={#RepoRoot}\apps\coursecraft\icons\coursecraft.ico
UninstallDisplayIcon={app}\coursecraft.exe
UninstallDisplayName=CourseCraft
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed={#InstallArch}
ArchitecturesInstallIn64BitMode={#InstallArch}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\ATTRIBUTION.md"; DestDir: "{app}"; Flags: ignoreversion

; Copies that could not be closed were set aside under these names.
[InstallDelete]
Type: files; Name: "{app}\coursecraft.exe.old*"

[UninstallDelete]
Type: files; Name: "{app}\coursecraft.exe.old*"

[Icons]
Name: "{autoprograms}\CourseCraft"; Filename: "{app}\coursecraft.exe"; IconFilename: "{app}\coursecraft.exe"
Name: "{autodesktop}\CourseCraft"; Filename: "{app}\coursecraft.exe"; IconFilename: "{app}\coursecraft.exe"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Classes\.ccraft"; ValueType: string; ValueName: ""; ValueData: "CourseCraft.Project"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\.ccraft\OpenWithProgids"; ValueType: string; ValueName: "CourseCraft.Project"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\CourseCraft.Project"; ValueType: string; ValueName: ""; ValueData: "CourseCraft project"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\CourseCraft.Project\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\coursecraft.exe,0"
Root: HKA; Subkey: "Software\Classes\CourseCraft.Project\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\coursecraft.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.cctheme"; ValueType: string; ValueName: ""; ValueData: "CourseCraft.ThemePack"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\.cctheme\OpenWithProgids"; ValueType: string; ValueName: "CourseCraft.ThemePack"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\CourseCraft.ThemePack"; ValueType: string; ValueName: ""; ValueData: "CourseCraft theme pack"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\CourseCraft.ThemePack\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\coursecraft.exe,0"
Root: HKA; Subkey: "Software\Classes\CourseCraft.ThemePack\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\coursecraft.exe"" ""%1"""

[Run]
Filename: "{app}\coursecraft.exe"; Description: "{cm:LaunchProgram,CourseCraft}"; Flags: nowait postinstall skipifsilent

[Code]
{ Whether a program still runs from this file: Windows then lets nobody write to it. }
function InUse(const Exe: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := False;
  if FileExists(Exe) then
  begin
    try
      Stream := TFileStream.Create(Exe, fmOpenReadWrite or fmShareExclusive);
      Stream.Free;
    except
      Result := True;
    end;
  end;
end;

function FreeWithin(const Exe: String; Milliseconds: Integer): Boolean;
begin
  Result := not InUse(Exe);
  while (not Result) and (Milliseconds > 0) do
  begin
    Sleep(250);
    Milliseconds := Milliseconds - 250;
    Result := not InUse(Exe);
  end;
end;

{ Whether a command line starts the command line tool or the server for AI assistants. They have
  no window and nothing to save. }
function IsTool(const CommandLine: String): Boolean;
var
  Rest: String;
  At: Integer;
begin
  Rest := Lowercase(CommandLine);
  At := Pos('coursecraft.exe', Rest);
  if At > 0 then
    Delete(Rest, 1, At + Length('coursecraft.exe') - 1);
  if Copy(Rest, 1, 1) = '"' then
    Delete(Rest, 1, 1);
  Rest := Trim(Rest) + ' ';
  Result := (At > 0) and ((Pos('mcp ', Rest) = 1) or (Pos('cli ', Rest) = 1));
end;

{ The copies running from Exe, as arguments for taskkill. Copies in other folders, such as the
  portable one, are left alone. Windows does not say where a copy started as administrator is:
  it counts too, since this is asked only while Exe is in use. }
function Copies(const Exe: String; ToolsOnly: Boolean): String;
var
  Locator, Service, Found, Item: Variant;
  I: Integer;
  Path, CommandLine: String;
begin
  Result := '';
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\CIMV2');
    Found := Service.ExecQuery('SELECT ProcessId, ExecutablePath, CommandLine FROM Win32_Process WHERE Name = "coursecraft.exe"');
    for I := 0 to Found.Count - 1 do
    begin
      Item := Found.ItemIndex(I);
      Path := '';
      CommandLine := '';
      if not VarIsNull(Item.ExecutablePath) then
        Path := Item.ExecutablePath;
      if not VarIsNull(Item.CommandLine) then
        CommandLine := Item.CommandLine;
      if ((Path = '') or (CompareText(Path, Exe) = 0)) and ((not ToolsOnly) or IsTool(CommandLine)) then
        Result := Result + ' /PID ' + IntToStr(Item.ProcessId);
    end;
  except
    Log('The running copies could not be listed: ' + GetExceptionMessage);
  end;
end;

{ Ask the copies to close, or end them with Force. }
procedure CloseCopies(const Found: String; Force, AsAdministrator: Boolean);
var
  Arguments, Program_: String;
  Code: Integer;
begin
  if Found = '' then
    Exit;
  Arguments := Trim(Found);
  if Force then
    Arguments := '/F ' + Arguments;
  Program_ := ExpandConstant('{sys}\taskkill.exe');
  if AsAdministrator then
    ShellExec('runas', Program_, Arguments, '', SW_HIDE, ewWaitUntilTerminated, Code)
  else
    Exec(Program_, Arguments, '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

{ Free Exe, so that it can be replaced or removed. False when the person chose to stop. }
function FreeProgram(const Exe: String): Boolean;
begin
  Result := True;
  if not InUse(Exe) then
    Exit;

  CloseCopies(Copies(Exe, True), True, False);
  if FreeWithin(Exe, 2000) then
    Exit;

  if SuppressibleMsgBox('CourseCraft is open and has to close.' + #13#10#13#10 +
    'Choose OK to close it. If it asks about unsaved work, answer there first.',
    mbConfirmation, MB_OKCANCEL, IDOK) <> IDOK then
  begin
    Result := False;
    Exit;
  end;
  CloseCopies(Copies(Exe, False), False, False);
  if FreeWithin(Exe, 10000) then
    Exit;

  if SuppressibleMsgBox('CourseCraft is still open.' + #13#10#13#10 +
    'If it is asking about unsaved work, answer it now, then choose OK. ' +
    'If it does not respond, choose OK to end it. Windows may ask for permission.',
    mbConfirmation, MB_OKCANCEL, IDOK) <> IDOK then
  begin
    Result := False;
    Exit;
  end;
  if InUse(Exe) then
    CloseCopies(Copies(Exe, False), True, False);
  if FreeWithin(Exe, 3000) then
    Exit;

  { Started as administrator: only an administrator can end it. }
  CloseCopies(Copies(Exe, False), True, True);
  if FreeWithin(Exe, 3000) then
    Exit;

  { Nothing ends it. Windows still lets a running program be renamed, so the new one can take its
    place. The next setup deletes the old file. }
  if not RenameFile(Exe, Exe + '.old' + GetDateTimeString('yyyymmddhhnnss', #0, #0)) then
    Log('The program in use could not be set aside');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not FreeProgram(ExpandConstant('{app}\coursecraft.exe')) then
    Result := 'CourseCraft is still open. Close it, then start Setup again.';
end;

function InitializeUninstall(): Boolean;
begin
  Result := FreeProgram(ExpandConstant('{app}\coursecraft.exe'));
end;
