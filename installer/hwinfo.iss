[Setup]
AppName=hwinfo
AppVersion=0.1.0
AppPublisher=hwinfo contributors
DefaultDirName={autopf}\hwinfo
DefaultGroupName=hwinfo
OutputDir=..\target\release
OutputBaseFilename=hwinfo-setup
Compression=lzma2/ultra64
SolidCompression=yes
ArchitecturesInstallIn64BitMode=x64compatible
ArchitecturesAllowed=x64compatible
PrivilegesRequired=lowest
SetupIconFile=..\target\release\hwinfo.exe
UninstallDisplayIcon={app}\hwinfo.exe

[Files]
Source: "..\target\release\hwinfo.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\hwinfo-gui.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\hwinfo CLI"; Filename: "{app}\hwinfo.exe"
Name: "{group}\hwinfo GUI"; Filename: "{app}\hwinfo-gui.exe"
Name: "{group}\Uninstall hwinfo"; Filename: "{uninstallexe}"

[Run]
Filename: "{app}\hwinfo.exe"; Parameters: "--version"; Description: "Verify installation"; Flags: postinstall nowait skipifnotsilent
Filename: "{app}\hwinfo-gui.exe"; Description: "Launch hwinfo GUI"; Flags: postinstall nowait skipifsilent

[Code]
function InitializeSetup: Boolean;
begin
  Result := True;
end;
