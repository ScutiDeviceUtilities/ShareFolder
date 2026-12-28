; Inno Setup script. packaging/build.ps1 makes the app first, then this: dist\ShareFolder-Setup.exe
#define AppExe "ShareFolder.exe"
#define Built "..\src-tauri\target\release\" + AppExe

[Setup]
; Never change AppId: Setup finds an installed copy by it.
AppId=ShareFolder
AppName=ShareFolder
AppVersion={#GetStringFileInfo(Built, "ProductVersion")}
DefaultDirName={autopf}\ShareFolder
; Asked at the first install and when the app is moved.
DisableDirPage=no
DisableProgramGroupPage=yes
; For the firewall rules. The app itself runs without administrator rights.
PrivilegesRequired=admin
; Windows 11
MinVersion=10.0.22000
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=ShareFolder-Setup
Compression=lzma
SolidCompression=yes
; The window asks before it closes during a session, so an update has to force it.
CloseApplications=force
UninstallDisplayIcon={app}\{#AppExe}
SetupIconFile=..\src-tauri\icons\icon.ico

#include "installer_existing.iss"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"

[InstallDelete]
; One that is not wanted any more would point to the old folder.
Type: files; Name: "{code:ShortcutFolder|desktop}\ShareFolder.lnk"; Check: IsMoving

[Files]
Source: "{#Built}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{code:ShortcutFolder|programs}\ShareFolder"; Filename: "{app}\{#AppExe}"; Check: ShortcutsFit
Name: "{code:ShortcutFolder|desktop}\ShareFolder"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon; Check: ShortcutsFit

[Run]
Filename: "{app}\{#AppExe}"; Description: "Launch ShareFolder"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
const
  WebView = 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

var
  UsersPage: TInputOptionWizardPage;
  SameAccount: Boolean;  { Setup runs as the user who started it, not as another administrator }

function RunHidden(const FileName, Params: String): Boolean;
var
  ExitCode: Integer;
begin
  Result := Exec(FileName, Params, '', SW_HIDE, ewWaitUntilTerminated, ExitCode) and (ExitCode = 0);
end;

{ -- firewall -- }

procedure RemoveRule(const Protocol: String);
begin
  RunHidden(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall delete rule name="ShareFolder (' + Protocol + ')"');
end;

function AddRule(const Protocol: String): Boolean;
begin
  { An update would add a second one. }
  RemoveRule(Protocol);
  Result := RunHidden(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall add rule name="ShareFolder (' + Protocol +
    ')" dir=in action=allow program="' + ExpandConstant('{app}\{#AppExe}') + '" protocol=' + Protocol +
    ' localport=26517 profile=private,domain remoteip=localsubnet');
end;

{ -- users -- }

function ForAllUsers: Boolean;
begin
  Result := UsersPage.SelectedValueIndex = 1;
end;

function ShortcutFolder(Kind: String): String;
begin
  if ForAllUsers then
    Result := ExpandConstant('{common' + Kind + '}')
  else
    Result := ExpandConstant('{user' + Kind + '}');
end;

{ An update by another administrator leaves the shortcuts of "Only me" as they are. }
function ShortcutsFit: Boolean;
begin
  Result := ForAllUsers or SameAccount;
end;

procedure RegisterPreviousData(PreviousDataKey: Integer);
begin
  if ForAllUsers then
    SetPreviousData(PreviousDataKey, 'ShortcutsFor', 'all')
  else
    SetPreviousData(PreviousDataKey, 'ShortcutsFor', 'me');
end;

procedure InitializeWizard;
var
  ExitCode: Integer;
begin
  { "Only me" would mean the administrator when another account approved Setup. }
  SameAccount := ExecAsOriginalUser(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -Command "if ([Environment]::GetFolderPath(''Programs'') -ne ''' +
    ExpandConstant('{userprograms}') + ''') { exit 3 }"', '', SW_HIDE, ewWaitUntilTerminated, ExitCode) and (ExitCode = 0);
  UsersPage := CreateInputOptionPage(wpSelectDir, 'Select Users', 'Who should get the shortcuts?',
    'The firewall rules always count for the whole PC. Each user has their own settings.', True, False);
  UsersPage.Add('Only me');
  UsersPage.Add('All users of this PC');
  UsersPage.CheckListBox.ItemEnabled[0] := SameAccount;
  if SameAccount and (GetPreviousData('ShortcutsFor', 'me') = 'me') then
    UsersPage.SelectedValueIndex := 0
  else
    UsersPage.SelectedValueIndex := 1;
end;

{ -- install -- }

{ Windows 11 comes with WebView2, but it can be removed. }
function HasWebView: Boolean;
var
  Version: String;
begin
  Result := (RegQueryStringValue(HKLM32, WebView, 'pv', Version) or RegQueryStringValue(HKCU, WebView, 'pv', Version)) and
    (Version <> '') and (Version <> '0.0.0.0');
  if not Result then
    SuppressibleMsgBox('ShareFolder cannot be installed on this PC: Microsoft Edge WebView2 Runtime is missing. ' +
      'Install it from Microsoft, then start Setup again.', mbCriticalError, MB_OK, IDOK);
end;

function InitializeSetup: Boolean;
begin
  Result := IsOnlySetup and ContinueWithExisting and HasWebView;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := ((PageID = UsersPage.ID) and Existing.Found) or ((PageID = wpSelectDir) and KeepsFolder);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Problem: String;
begin
  Result := True;
  if (CurPageID <> wpSelectDir) or WizardSilent then
    exit;
  Problem := PlaceProblem(WizardDirValue);
  Result := Problem = '';
  if not Result then
    MsgBox(Problem, mbError, MB_OK);
end;

{ Windows closes only programs in the new folder by itself. }
procedure RegisterExtraCloseApplicationsResources;
begin
  if Moving then
    RegisterExtraCloseApplicationsResource(False, AddBackslash(Existing.Folder) + '{#AppExe}');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := PlaceProblem(ExpandConstant('{app}'));
  if (Result = '') and Moving and not ShortcutsFit then
    Result := 'The shortcuts belong to another account. Start Setup from that account to move the app.';
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Tcp, Udp: Boolean;
begin
  if CurStep <> ssPostInstall then
    exit;
  Tcp := AddRule('TCP');
  Udp := AddRule('UDP');
  if not (Tcp and Udp) then
    SuppressibleMsgBox('A firewall rule could not be added, so other laptops may not reach this one. ' +
      'Start Setup again and choose Repair.', mbError, MB_OK, IDOK);
  RemoveOldCopy(['{#AppExe}']);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep <> usUninstall then
    exit;
  { A running copy would keep its file. }
  RunHidden(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#AppExe}');
  RemoveRule('TCP');
  RemoveRule('UDP');
end;
