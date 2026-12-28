; Inno Setup 6 script for unpackaged LiteMD.
; Usually built via: pwsh apps\windows\build.ps1 -Rid win-x64

#ifndef MyArch
  #define MyArch "win-x64"
#endif
#ifndef MyVersion
  #define MyVersion "0.1.0"
#endif

[Setup]
AppId={{6B7C5D2E-4A19-4F0D-9C36-0A3D0E5A7B11}
AppName=LiteMD
AppVersion={#MyVersion}
AppPublisher=LiteMD
DefaultDirName={autopf}\LiteMD
DefaultGroupName=LiteMD
DisableProgramGroupPage=yes
OutputDir=dist
OutputBaseFilename=LiteMD-{#MyVersion}-{#MyArch}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=LiteMD\Assets\LiteMD.ico
PrivilegesRequired=lowest
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=no
UsePreviousAppDir=yes
#if MyArch == "win-arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif

[Files]
Source: "LiteMD\bin\publish\{#MyArch}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\LiteMD"; Filename: "{app}\LiteMD.exe"
Name: "{autodesktop}\LiteMD"; Filename: "{app}\LiteMD.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加任务:"

[Registry]
Root: HKA; Subkey: "Software\Classes\.md"; ValueType: string; ValueName: ""; ValueData: "LiteMD.Markdown"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.markdown"; ValueType: string; ValueName: ""; ValueData: "LiteMD.Markdown"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mdown"; ValueType: string; ValueName: ""; ValueData: "LiteMD.Markdown"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mkd"; ValueType: string; ValueName: ""; ValueData: "LiteMD.Markdown"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\LiteMD.Markdown"; ValueType: string; ValueName: ""; ValueData: "LiteMD Markdown Document"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\LiteMD.Markdown\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\LiteMD.exe,0"
Root: HKA; Subkey: "Software\Classes\LiteMD.Markdown\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\LiteMD.exe"" ""%1"""
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\LiteMD.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\LiteMD.exe"; Flags: uninsdeletekey
