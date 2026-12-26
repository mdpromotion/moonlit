$ErrorActionPreference = 'Stop'
$dest = Join-Path $env:LOCALAPPDATA 'Promotion Software\Promotion Cinema'
$bin = Join-Path $dest 'bin'
$exe = Join-Path $dest 'promotion-cinema.exe'
New-Item -ItemType Directory -Force $bin | Out-Null
foreach ($tool in 'ffprobe.exe','ffmpeg.exe') {
    if (!(Test-Path (Join-Path $bin $tool)) -and !(Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "Missing $tool. Install FFmpeg (winget install Gyan.FFmpeg) and restart PowerShell."
    }
}
Push-Location $PSScriptRoot
try {
    $env:Path = "$HOME\.cargo\bin;$env:Path"
    if (Test-Path -LiteralPath 'Cargo.toml') {
        cargo build --locked --release --target-dir target\install
        if ($LASTEXITCODE) { throw 'Cargo build failed' }
        $source = 'target\install\release\promotion-cinema.exe'
    } else {
        $source = 'promotion-cinema.exe'
        if (!(Test-Path -LiteralPath $source)) { throw 'Extract the entire Windows archive first.' }
    }
    $missing = @('mpv.com','mpv.exe' | Where-Object {
        !(Test-Path (Join-Path $bin $_)) -and !(Get-Command $_ -ErrorAction SilentlyContinue)
    })
    if ($missing.Count) {
        $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
        if ($arch -ne 'AMD64') {
            throw "Install mpv for $arch (mpv.com and mpv.exe) on PATH and restart PowerShell."
        }
        $archive = Join-Path $env:TEMP ("cinema-" + [guid]::NewGuid() + ".7z")
        try {
            $url = 'https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-x86_64-20261210-git-afd386480c.7z'
            curl.exe --fail --location --output $archive $url
            if ($LASTEXITCODE -or (Get-FileHash $archive).Hash -ne 'F91B579ECBBF620C7DCD4DE100E5A79589FB5EA224E9D2E95C78C792D5EEA63A') {
                throw 'mpv download or checksum failed'
            }
            tar.exe -xf $archive -C $bin
            if ($LASTEXITCODE) { throw 'mpv extraction failed' }
        } finally {
            Remove-Item $archive -Force -ErrorAction SilentlyContinue
        }
    }
    Copy-Item -LiteralPath $source -Destination $exe -Force
    $desktop = [Environment]::GetFolderPath('DesktopDirectory')
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $desktop 'Promotion Cinema.lnk'))
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $dest
    $shortcut.IconLocation = "$exe,0"
    $shortcut.Description = 'Promotion Cinema by Promotion Software'
    $shortcut.Save()
    Write-Output $exe
} finally {
    Pop-Location
}
