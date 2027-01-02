; Per-user Windows installer for RuneRing (modeled after anomalyco/hex's Inno Setup layout).
;
; Installs to %LOCALAPPDATA%\Programs\RuneRing (no admin/UAC required, writable for in-app
; self-updates), registers a clean Apps & Features uninstaller, adds Start Menu & Send To
; shortcuts (opening the Ring directly with zero CLI arguments), and optionally registers
; background tray startup (`runering-app.exe --daemon`).
;
; Compile with scripts/build-windows-installer.ps1:
;   ISCC.exe /DAppVersion=0.4.0 /DArch=x64 /DExecutable=<runering-app.exe> /DOutputDir=<dist> packaging\windows\runering.iss

#ifndef AppVersion
  #error Pass /DAppVersion=<version>
#endif
#ifndef Arch
  #error Pass /DArch=x64 or /DArch=arm64
#endif
#ifndef Executable
  #error Pass /DExecutable=<path to runering-app.exe>
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif

#if Arch == "x64"
  #define AllowedArchitectures "x64os"
#elif Arch == "arm64"
  #define AllowedArchitectures "arm64"
#else
  #error Arch must be x64 or arm64
#endif

[Setup]
; Stable AppId ensures clean in-place upgrades and a single Apps & Features entry.
AppId={{8D6B2A4E-4B9E-4F1D-9A7C-2E5A9B0F3C11}
AppName=RuneRing
AppVersion={#AppVersion}
AppVerName=RuneRing {#AppVersion}
AppPublisher=RuneRing
AppPublisherURL=https://ring.ar7al.dev
AppSupportURL=https://github.com/AbdelilahOu/RuneRing/issues
AppUpdatesURL=https://github.com/AbdelilahOu/RuneRing/releases
PrivilegesRequired=lowest
ArchitecturesAllowed={#AllowedArchitectures}
ArchitecturesInstallIn64BitMode={#AllowedArchitectures}
DefaultDirName={localappdata}\Programs\RuneRing
DisableDirPage=no
DisableProgramGroupPage=yes
UninstallFilesDir={app}\uninstall
UninstallDisplayName=RuneRing
UninstallDisplayIcon={app}\runering.ico
SetupIconFile=..\..\assets\icons\runering.ico
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename=RuneRing-Setup-{#AppVersion}-windows-{#Arch}
CloseApplications=yes
RestartApplications=no
MinVersion=10.0

[Tasks]
Name: "desktopicon"; Description: "Create a &Desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked
Name: "autostart"; Description: "Start RuneRing quietly in the system tray when Windows starts"; GroupDescription: "Startup:"; Flags: checkedonce

[Files]
Source: "{#Executable}"; DestDir: "{app}"; DestName: "runering-app.exe"; Flags: ignoreversion
Source: "..\..\assets\icons\runering.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; Start Menu & Desktop shortcuts run with NO arguments so the Ring opens immediately.
Name: "{userprograms}\RuneRing"; Filename: "{app}\runering-app.exe"; IconFilename: "{app}\runering.ico"; WorkingDir: "{%USERPROFILE|{app}}"; Comment: "RuneRing radial file & action menu"
Name: "{userdesktop}\RuneRing"; Filename: "{app}\runering-app.exe"; IconFilename: "{app}\runering.ico"; WorkingDir: "{%USERPROFILE|{app}}"; Comment: "RuneRing radial file & action menu"; Tasks: desktopicon
; Windows Explorer "Send To -> RuneRing" opens the context-aware ring for selected files.
Name: "{userappdata}\Microsoft\Windows\SendTo\RuneRing"; Filename: "{app}\runering-app.exe"; IconFilename: "{app}\runering.ico"; WorkingDir: "{%USERPROFILE|{app}}"; Comment: "Open selected files in RuneRing"

[Registry]
; Optional login autostart launches quietly in the system tray (`--daemon`).
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "RuneRing"; ValueData: """{app}\runering-app.exe"" --daemon"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
; Open the Ring right after installation finishes (skipped during silent CI tests).
Filename: "{app}\runering-app.exe"; Description: "Open RuneRing now"; Flags: postinstall nowait skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\runering-app.exe.old"
Type: files; Name: "{localappdata}\RuneRing\runering.sock"

[Code]
procedure StopRunningRuneRing();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -WindowStyle Hidden -Command ' +
    '"Get-Process runering-app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 300"',
    '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningRuneRing();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  StopRunningRuneRing();
  Result := True;
end;
