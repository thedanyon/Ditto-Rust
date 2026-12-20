#ifndef BinPath
  #define BinPath "target\release\DittoRS.exe"
#endif
#ifndef OutputName
  #define OutputName "DittoRS-Setup"
#endif

[Setup]
AppId={{B9F2E7A1-4D8C-4F2B-9A3E-1C6D8E4F2A10}
AppName=Ditto-RS
AppVersion=1.0.0
AppPublisher=Ditto-RS
DefaultDirName={autopf}\DittoRS
DefaultGroupName=Ditto-RS
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=dist
OutputBaseFilename={#OutputName}
SetupIconFile=res\Ditto.ico
UninstallDisplayIcon={app}\DittoRS.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
AppMutex=Local\DittoRsSingleInstanceMutex
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "startup"; Description: "Start Ditto-RS automatically when Windows starts"; GroupDescription: "Windows Startup:"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#BinPath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "ditto-rs.ini.example"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Ditto-RS"; Filename: "{app}\DittoRS.exe"
Name: "{autoprograms}\Uninstall Ditto-RS"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Ditto-RS"; Filename: "{app}\DittoRS.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "DittoRS"; ValueData: """{app}\DittoRS.exe"""; Flags: uninsdeletevalue; Tasks: startup

[Run]
Filename: "{app}\DittoRS.exe"; Description: "{cm:LaunchProgram,Ditto-RS}"; Flags: nowait postinstall skipifsilent
