; STAYCORE v1.0.0 — Inno Setup 6 Windows Installer Script (MIT Open Source)
; Clean install layout: only STAYCORE.exe + docs\ subfolder (no loose .md/.ico clutter).

#define MyAppName "STAYCORE"
#define MyAppVersion "1.0.0"
#define MyAppPublisher "STAYCORE Contributors"
#define MyAppExeName "STAYCORE.exe"
#define MyAppDescription "Offline Hospitality Management System (Open Source)"

[Setup]
AppId={{8F6C2B41-3D9E-4A72-B6E1-95D4C2F8A100}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} v{#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppComments={#MyAppDescription}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\LICENSE
InfoBeforeFile=README_OPENSOURCE.txt
OutputDir=..\dist-installer
OutputBaseFilename=STAYCORE-Setup-v{#MyAppVersion}
SetupIconFile=..\assets\Icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName} v{#MyAppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
; Single standalone executable (all app logic, UI, icon & styles compiled inside)
Source: "..\target\release\staycore-ui.exe"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
; Open-source documentation neatly grouped in docs\ subfolder
Source: "..\README.md"; DestDir: "{app}\docs"; Flags: ignoreversion isreadme
Source: "README_OPENSOURCE.txt"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\DONATE.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\assets\donate_duitnow_qr.jpg"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\CHANGELOG.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\CONTRIBUTING.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\SECURITY.md"; DestDir: "{app}\docs"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; Comment: "{#MyAppDescription}"
Name: "{autoprograms}\{#MyAppName} README & Support"; Filename: "{app}\docs\README_OPENSOURCE.txt"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; Tasks: desktopicon; Comment: "{#MyAppDescription}"

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
