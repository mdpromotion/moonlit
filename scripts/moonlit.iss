#define Input "..\target\setup-" + Arch + "\"

[Setup]
AppId=PromotionSoftware.Moonlit
AppName=Moonlit
AppPublisher=Promotion Software
AppVersion={#AppVer}
DefaultDirName={localappdata}\Programs\Moonlit
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
MinVersion=10.0
#if Arch == "arm64"
ArchitecturesAllowed=arm64
#elif Arch == "x64"
ArchitecturesAllowed=x64compatible
#else
ArchitecturesAllowed=x86compatible
#endif
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\moonlit.exe
WizardStyle=modern
OutputDir=..\target\dist
OutputBaseFilename=moonlit-windows-{#Arch}-setup
Compression=lzma2/fast
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[CustomMessages]
en.WebView=Install Microsoft WebView2 for the library (requires internet)
ru.WebView=Установить Microsoft WebView2 для медиатеки (нужен интернет)
en.FFmpeg=Install FFmpeg and ffprobe for scanning and thumbnails
ru.FFmpeg=Установить FFmpeg и ffprobe для сканирования и миниатюр
en.Player=Install mpv for video playback
ru.Player=Установить mpv для воспроизведения видео
en.Failed=Could not install WebView2. Check your internet connection and retry.
ru.Failed=Не удалось установить WebView2. Проверьте подключение к интернету и повторите попытку.

[Tasks]
Name: "webview"; Description: "{cm:WebView}"; Check: NeedsWebView
Name: "ffmpeg"; Description: "{cm:FFmpeg}"
Name: "mpv"; Description: "{cm:Player}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "{#Input}MicrosoftEdgeWebview2Setup.exe"; Flags: dontcopy
Source: "{#Input}moonlit.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Input}ffmpeg.exe"; DestDir: "{app}\bin"; Tasks: ffmpeg; Flags: ignoreversion
Source: "{#Input}ffprobe.exe"; DestDir: "{app}\bin"; Tasks: ffmpeg; Flags: ignoreversion
Source: "{#Input}mpv.exe"; DestDir: "{app}\bin"; Tasks: mpv; Flags: ignoreversion
Source: "{#Input}mpv.com"; DestDir: "{app}\bin"; Tasks: mpv; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Moonlit"; Filename: "{app}\moonlit.exe"
Name: "{userdesktop}\Moonlit"; Filename: "{app}\moonlit.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\moonlit.exe"; Description: "{cm:LaunchProgram,Moonlit}"; Flags: nowait postinstall skipifsilent

[Code]
function HasRuntime(Root: Integer): Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(Root,
    'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
    'pv', Version) and (Version <> '') and (Version <> '0.0.0.0');
end;

function NeedsWebView: Boolean;
begin
  Result := not (HasRuntime(HKLM32) or HasRuntime(HKCU));
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ExitCode: Integer;
begin
  Result := '';
  if WizardIsTaskSelected('webview') and NeedsWebView then
  begin
    ExtractTemporaryFile('MicrosoftEdgeWebview2Setup.exe');
    if not Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'),
        '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, ExitCode)
        or NeedsWebView then
      Result := CustomMessage('Failed');
  end;
end;
