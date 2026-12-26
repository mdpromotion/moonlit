<div align="center">

# Promotion Cinema

**A local movie and TV library that remembers where you stopped.**

[Install](#install) · [First run](#first-run) · [Controls](#controls) · [Build from source](#build-from-source) · [Contribute](CONTRIBUTING.md)

</div>

![The library showing a series in progress, watched episodes and hidden previews](docs/screenshots/library.png)

Add your video folders and pick a title. Promotion Cinema groups episodes, saves the current frame and playback position, and carries your audio and subtitle choices across a series. Unwatched episodes after the season premiere have blurred previews.

The library runs locally using **Rust**, **SQLite**, **FFmpeg** and **mpv**. Playback needs no account or media server.

| Movies | Audio and subtitles |
| --- | --- |
| [![Movie grid with watch progress](docs/screenshots/movies.png)](docs/screenshots/movies.png) | [![Track preferences for a series](docs/screenshots/tracks.png)](docs/screenshots/tracks.png) |

*Screenshots show the Windows library interface with fictional titles and sample artwork.*

## Install

Choose a successful run under [GitHub Actions → Build](https://github.com/mdpromotion/promotion-cinema/actions/workflows/build.yml) and download the artifact for your machine. Sign in to GitHub to download artifacts. Extract the outer ZIP to find the application archive and its SHA-256 file. If no builds are available, [build from source](#build-from-source).

| System | Artifact suffix | Playback |
| --- | --- | --- |
| Windows 10 / 11 | `windows-x64`, `windows-arm64`, `windows-x86` | Embedded mpv with custom controls |
| Linux (Ubuntu 24.04) | `linux-x64`, `linux-arm64` | Experimental, separate mpv window |
| macOS | `macos-arm64` (Apple silicon), `macos-x64` (Intel) | Experimental, separate mpv window |

The archives contain the app. Install the media tools separately as described below.

### Windows

1. Install the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) if missing. Install [FFmpeg](https://ffmpeg.org/download.html) with both `ffmpeg.exe` and `ffprobe.exe` on your PATH. On x64, run `winget install Gyan.FFmpeg` and reopen PowerShell.
2. On ARM64 or 32-bit Windows, install a compatible [mpv build](https://mpv.io/installation/) with both `mpv.com` and `mpv.exe` on PATH. On x64 Windows the installer downloads a checksum-verified mpv build if needed.
3. Extract the inner Windows ZIP. Open PowerShell in the folder containing `promotion-cinema.exe` and run the following command.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1
```

Open **Promotion Cinema** from the desktop shortcut. To update, close the app and run the installer from a freshly extracted archive. The installer keeps your library database.

### Linux

On Ubuntu 24.04, run these commands from the extracted artifact directory. Substitute `arm64` for `x64` on ARM machines.

```sh
sudo apt install ffmpeg mpv libgtk-3-0t64 libwebkit2gtk-4.1-0
tar -xzf promotion-cinema-linux-x64.tar.gz
./promotion-cinema
```

### macOS

With [Homebrew](https://brew.sh/) installed, run the following in Terminal. Substitute `x64` for `arm64` on Intel Macs. These builds are unsigned command-line executables. If macOS blocks a downloaded build, you can build it locally from source.

```sh
brew install ffmpeg mpv
tar -xzf promotion-cinema-macos-arm64.tar.gz
./promotion-cinema
```

## First run

1. Click **Add folder**. To add more folders or refresh the scan, use the folder icon beside search. Removing a folder from the library leaves the videos on disk.
2. Use names such as `Still.Water.2025.mkv` and `The.Last.Ridge.S01E03.Into.the.Pines.mp4` to help identify movies and episodes. Search by title or episode code, such as `S01E03`.
3. Click the headphones to choose audio and subtitles. The player prefers English audio when available. Choose **Off** to remember that a track should stay disabled.
4. Click **Play** or **Resume**. The circular arrow starts the selected title over.

You can also pass one or more folder paths at launch. For example, on Windows use

```powershell
& "$env:LOCALAPPDATA\Promotion Software\Promotion Cinema\promotion-cinema.exe" "D:\Movies" "D:\Series"
```

English is the default interface language. The **RU / EN** button switches between English and Russian.

## Controls

| Windows player | Action |
| --- | --- |
| Space | Play or pause |
| Left / Right | Seek five seconds |
| Up / Down · M | Adjust volume · Toggle mute |
| A · S | Choose audio · Choose subtitles |
| F or double-click | Toggle fullscreen |
| Esc | Dismiss a menu or leave fullscreen |
| Ctrl + left click | Toggle always on top in the library or player |
| Top-left arrow | Return to the library |

On Linux and macOS, use mpv's controls. **Space** pauses, **F** toggles fullscreen and **Q** quits playback. The library stays open while you watch.

## Local data

The following folders contain `cinema.sqlite3`, including local file paths, preferences, thumbnails and progress. Close the app before backing up the folder.

| System | Folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\Promotion Software\Promotion Cinema` |
| Linux | `$XDG_DATA_HOME/Promotion Software/Promotion Cinema` (defaults to `~/.local/share/Promotion Software/Promotion Cinema`) |
| macOS | `~/Library/Application Support/Promotion Software/Promotion Cinema` |

If a scan fails, check `ffprobe -version` and `ffmpeg -version` in a new terminal. If playback fails, check `mpv --version` and confirm the file plays in mpv directly. On Windows, the installer may have placed mpv in the data folder's `bin` directory.

## Build from source

Install [Rust stable](https://rustup.rs/), Git and the runtime dependencies above. Windows needs Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK. On macOS install Xcode Command Line Tools with `xcode-select --install`. On Ubuntu install `build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libxdo-dev`.

```sh
git clone https://github.com/mdpromotion/promotion-cinema.git
cd promotion-cinema
cargo build --release --locked
```

Run `target/release/promotion-cinema` (with `.exe` on Windows). On Windows you can instead run `install.ps1` from the repository root to build, install and create a desktop shortcut.

See [CONTRIBUTING.md](CONTRIBUTING.md) for tests, packaging and pull requests.
