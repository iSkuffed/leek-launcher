; The Windows installer, made by build-windows.sh with Inno Setup:
;   iscc /DVersion=0.1.0 /DSource=path\to\folder\with\leek-launcher.exe packaging\leek-launcher.iss
; It installs for the current user only (no admin prompt), into
; %LOCALAPPDATA%\Programs\Leek Launcher, so the self-updater can swap the exe in place.
; Settings (%APPDATA%\leek-launcher) and logs and downloads (%LOCALAPPDATA%\leek-launcher)
; survive an uninstall.

#ifndef Version
  #error Pass the version: iscc /DVersion=x.y.z
#endif
#ifndef Source
  #error Pass the folder that holds leek-launcher.exe: iscc /DSource=...
#endif

[Setup]
; never change the AppId: it is how a new installer finds the old install to upgrade
AppId={{D349539A-B3BF-4734-9F27-AB5CB9C51E0E}
AppName=Leek Launcher
AppVersion={#Version}
AppVerName=Leek Launcher {#Version}
AppPublisher=iSkuffed
AppPublisherURL=https://leek-launcher.leeklauncher.workers.dev/
AppSupportURL=https://github.com/iSkuffed/leek-launcher/issues
DefaultDirName={autopf}\Leek Launcher
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\leek-launcher.exe
UninstallDisplayName=Leek Launcher
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
; a running launcher is asked to close before its files are replaced
CloseApplications=yes
OutputBaseFilename=leek-launcher-{#Version}-windows-x86_64-setup

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Source}\leek-launcher.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Leek Launcher"; Filename: "{app}\leek-launcher.exe"
Name: "{autodesktop}\Leek Launcher"; Filename: "{app}\leek-launcher.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\leek-launcher.exe"; Description: "{cm:LaunchProgram,Leek Launcher}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; what the self-updater leaves beside the exe
Type: files; Name: "{app}\leek-launcher.exe.old"
Type: files; Name: "{app}\leek-launcher.exe.new"
Type: files; Name: "{app}\.leek-launcher-update.part"
