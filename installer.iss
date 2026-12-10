; Installateur optirust (Inno Setup 6). Compilé par la CI: iscc /DMyVersion=x.y.z installer.iss
#ifndef MyVersion
  #define MyVersion "0.0.0"
#endif

[Setup]
AppId={{6B0C9E59-4D7B-4E36-9F0E-0A7C1E5D2B11}
AppName=optirust
AppVersion={#MyVersion}
AppPublisher=optirust
DefaultDirName=D:\optimiseur
DisableDirPage=no
DefaultGroupName=optirust
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=target\release
OutputBaseFilename=optirust-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\optirust-gui.exe

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "Créer un raccourci sur le Bureau"

[Files]
Source: "target\release\optirust-gui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\optirust.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\optirust"; Filename: "{app}\optirust-gui.exe"
Name: "{autodesktop}\optirust"; Filename: "{app}\optirust-gui.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\optirust-gui.exe"; Description: "Lancer optirust"; Flags: nowait postinstall skipifsilent shellexec

[UninstallRun]
; Arrête l'overlay et retire le démarrage automatique (les réglages Windows restent: les
; restaurer avant, depuis la page Sauvegardes).
Filename: "taskkill"; Parameters: "/F /IM optirust-gui.exe"; Flags: runhidden; RunOnceId: "stop"
Filename: "schtasks"; Parameters: "/Delete /TN optirust-agent /F"; Flags: runhidden; RunOnceId: "task"
