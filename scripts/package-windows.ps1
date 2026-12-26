param(
    [Parameter(Mandatory)]
    [ValidateSet('x86_64-pc-windows-msvc', 'i686-pc-windows-msvc', 'aarch64-pc-windows-msvc')]
    [string]$Target
)

$ErrorActionPreference = 'Stop'
$platforms = @{
    'x86_64-pc-windows-msvc' = @('x64', 0x8664)
    'i686-pc-windows-msvc' = @('x86', 0x014c)
    'aarch64-pc-windows-msvc' = @('arm64', 0xaa64)
}
$arch, $machine = $platforms[$Target]
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $exe = "target\$Target\release\moonlit.exe"
    if ($arch -eq 'x64' -and !(Test-Path $exe)) {
        $exe = 'target\release\moonlit.exe'
    }
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path $exe).Path)
    $pe = [BitConverter]::ToInt32($bytes, 0x3c)
    if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550 -or
        [BitConverter]::ToUInt16($bytes, $pe + 4) -ne $machine) {
        throw "Expected a Windows $arch executable"
    }
    $iscc = @(
        "$env:ProgramFiles\Inno Setup 7\ISCC.exe"
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (!$iscc) { $iscc = (Get-Command ISCC.exe -ErrorAction Stop).Source }
    $sevenZip = "$env:ProgramFiles\7-Zip\7z.exe"
    $stage = (New-Item -ItemType Directory -Force "target\setup-$arch").FullName
    function Get-VerifiedArchive($Url, $Hash, $File) {
        if ($Hash -notmatch '^[a-f0-9]{64}$') { throw "Missing SHA-256 for $Url" }
        if (!(Test-Path $File) -or (Get-FileHash $File).Hash -ne $Hash) {
            curl.exe --fail --silent --show-error --location --retry 3 -o $File $Url
            if ($LASTEXITCODE -or (Get-FileHash $File).Hash -ne $Hash) {
                throw "Download or checksum failed for $Url"
            }
        }
    }

    $mpv = @{
        x64 = @('x86_64', '9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5')
        arm64 = @('aarch64', '2d6c2be4386b90a7f93340df0382272b16769849e1002a055a85dbc7a31786d9')
        x86 = @('i686', '4beccad6cfb402316774601f17a7b5627571545175fbb1af4e6407e1428850ee')
    }
    $cpu, $hash = $mpv[$arch]
    Get-VerifiedArchive "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-$cpu-20261210-git-afd386480c.7z" $hash "$stage\mpv-dev.7z"

    if ($arch -eq 'x86') {
        $url = 'https://github.com/sudo-nautilus/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win32-lgpl.zip'
        $hash = '2eb76bb542f299a117b523853aa4ad901f18286ad7b575cea02505473b174789'
    } else {
        $platform = if ($arch -eq 'arm64') { 'winarm64' } else { 'win64' }
        $headers = @{}
        if ($env:GH_TOKEN) { $headers.Authorization = "Bearer $env:GH_TOKEN" }
        $release = Invoke-RestMethod 'https://api.github.com/repos/FFmpeg-Builds/FFmpeg-Builds/releases/latest' -Headers $headers
        $asset = $release.assets | Where-Object name -eq "ffmpeg-master-latest-$platform-lgpl.zip"
        $url = $asset.browser_download_url
        $hash = $asset.digest -replace '^sha256:', ''
    }
    Get-VerifiedArchive $url $hash "$stage\ffmpeg.zip"
    & $sevenZip e -y "-o$stage" "$stage\ffmpeg.zip" '*/bin/ffmpeg.exe' '*/bin/ffprobe.exe' | Out-Null
    if ($LASTEXITCODE) { throw 'FFmpeg extraction failed' }
    & $sevenZip e -y "-o$stage" "$stage\mpv-dev.7z" -r libmpv-2.dll | Out-Null
    if ($LASTEXITCODE -or !(Test-Path "$stage\libmpv-2.dll")) { throw 'libmpv extraction failed' }

    $bootstrap = "$stage\MicrosoftEdgeWebview2Setup.exe"
    curl.exe --fail --silent --show-error --location --retry 3 -o $bootstrap 'https://go.microsoft.com/fwlink/p/?LinkId=2124703'
    if ($LASTEXITCODE) { throw 'WebView2 bootstrapper download failed' }
    $signature = Get-AuthenticodeSignature $bootstrap
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '^CN=Microsoft Corporation,') {
        throw 'Invalid Microsoft WebView2 signature'
    }
    Copy-Item $exe "$stage\moonlit.exe" -Force
    $version = (Get-Item $exe).VersionInfo.ProductVersion
    & $iscc /Q "/DArch=$arch" "/DAppVer=$version" "$PSScriptRoot\moonlit.iss"
    if ($LASTEXITCODE) { throw 'Inno Setup compilation failed' }
    Get-FileHash "target\dist\moonlit-windows-$arch-setup.exe"
} finally {
    Pop-Location
}
