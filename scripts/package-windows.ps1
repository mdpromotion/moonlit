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
    $exe = "target\$Target\release\promotion-cinema.exe"
    if ($arch -eq 'x64' -and !(Test-Path $exe)) {
        $exe = 'target\release\promotion-cinema.exe'
    }
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path $exe).Path)
    $pe = [BitConverter]::ToInt32($bytes, 0x3c)
    if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550 -or
        [BitConverter]::ToUInt16($bytes, $pe + 4) -ne $machine) {
        throw "Expected a Windows $arch executable"
    }
    $archive = "promotion-cinema-windows-$arch.zip"
    New-Item -ItemType Directory -Force target\dist | Out-Null
    Compress-Archive -Path $exe, install.ps1, README.md -DestinationPath "target\dist\$archive" -Force
    $hash = (Get-FileHash "target\dist\$archive" -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $archive" | Set-Content "target\dist\$archive.sha256" -Encoding ascii
    Write-Output "$hash  $archive"
} finally {
    Pop-Location
}
