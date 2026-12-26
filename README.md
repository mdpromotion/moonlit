<div align="center">

# Moonlit

**A desktop media library and player for your own movies and TV shows.**

[![Latest release](https://img.shields.io/github/v/release/mdpromotion/moonlit?label=Release&color=745ac9)](https://github.com/mdpromotion/moonlit/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/mdpromotion/moonlit/total?label=Downloads&color=397b99)](https://github.com/mdpromotion/moonlit/releases)

**[Download for Windows x64](https://github.com/mdpromotion/moonlit/releases/latest/download/moonlit-windows-x64-setup.exe)** · [All platforms](#install) · [First run](#first-run) · [Controls](#controls) · [Contribute](CONTRIBUTING.md)

</div>

![The library showing a series in progress, watched episodes and hidden previews](docs/screenshots/library.png)

Point Moonlit at your video folders. It groups episodes by series and season, so you can search for a title or jump straight to an episode like **S02E04**. Everything runs on your computer without an account or media server.

- **Pick up where you left off.** See the frame where you stopped and resume from that point.
- **Avoid spoilers.** After the season premiere, previews stay blurred for unwatched episodes.
- **Choose tracks once.** Moonlit remembers audio and subtitle preferences across a series.
- **Find a scene.** On Windows, hover over the timeline to preview a frame before seeking.

| Movies | Audio and subtitles |
| --- | --- |
| [![Movie grid with watch progress](docs/screenshots/movies.png)](docs/screenshots/movies.png) | [![Track preferences for a series](docs/screenshots/tracks.png)](docs/screenshots/tracks.png) |

*Screenshots show the Windows library interface with fictional titles and sample artwork.*

## Install

Choose a file from the [latest release](https://github.com/mdpromotion/moonlit/releases/latest). Most Windows PCs use the **x64** installer.

| System | Download | Playback |
| --- | --- | --- |
| [Windows 10 / 11](#windows) | [x64](https://github.com/mdpromotion/moonlit/releases/latest/download/moonlit-windows-x64-setup.exe) · [arm64](https://github.com/mdpromotion/moonlit/releases/latest/download/moonlit-windows-arm64-setup.exe) · [x86](https://github.com/mdpromotion/moonlit/releases/latest/download/moonlit-windows-x86-setup.exe) | Embedded mpv with custom controls |
| [Linux (Ubuntu 24.04)](#linux) | [x64](https://github.com/mdpromotion/moonlit/releases/latest/download/moonlit-linux-x64.tar.gz) · [arm64](https://github.com/mdpromotion/moonlit/releases/latest/download/moonlit-linux-arm64.tar.gz) | Experimental, separate mpv window |
| [macOS](#macos) | [Apple silicon](https://github.com/mdpromotion/moonlit/releases/latest/download/moonlit-macos-arm64.tar.gz) · [Intel](https://github.com/mdpromotion/moonlit/releases/latest/download/moonlit-macos-x64.tar.gz) | Experimental, separate mpv window |

Linux and macOS archives have matching SHA-256 files on the release page. For development builds, see [GitHub Actions](https://github.com/mdpromotion/moonlit/actions/workflows/build.yml) or [build from source](#build-from-source).

### Windows

1. Download and run `moonlit-windows-x64-setup.exe`. Choose `arm64` for Windows on Arm or `x86` for 32-bit Windows.
2. Keep the recommended options checked and click **Install**. If WebView2 is missing, the wizard offers to install it using Microsoft's online installer. The included FFmpeg, ffprobe and mpv run from Moonlit's own `bin` folder. Uncheck a media component only if you already have both of its executables on PATH.
3. Click **Finish** to launch Moonlit. You can reopen it from Start or the optional desktop shortcut.

To update, close Moonlit and run the new installer. Updates and uninstall leave your library intact.

### Linux

On Ubuntu 24.04, run these commands from the directory containing the downloaded archive. Substitute `arm64` for `x64` on ARM machines.

```sh
sudo apt install ffmpeg mpv libgtk-3-0t64 libwebkit2gtk-4.1-0
tar -xzf moonlit-linux-x64.tar.gz
./moonlit
```

### macOS

With [Homebrew](https://brew.sh/) installed, run the following in Terminal from the download directory. Substitute `x64` for `arm64` on Intel Macs. These builds are unsigned command-line executables. If macOS blocks a downloaded build, you can build it locally from source.

```sh
brew install ffmpeg mpv
tar -xzf moonlit-macos-arm64.tar.gz
./moonlit
```

## First run

1. Click **Add folder**. To add more folders or refresh the scan, use the folder icon beside search. Removing a folder from the library leaves the videos on disk.
2. Use names such as `Still.Water.2025.mkv` and `The.Last.Ridge.S01E03.Into.the.Pines.mp4` to help identify movies and episodes. Search by title or episode code, such as `S01E03`.
3. Click the headphones to choose audio and subtitles. The player prefers English audio when available. Choose **Off** to remember that a track should stay disabled.
4. Click **Play** or **Resume**. The circular arrow starts the selected title over.

**Scanned file extensions**

`.mkv` `.mp4` `.avi` `.mov` `.m4v` `.ts` `.m2ts` `.webm` `.wmv` `.flv` `.mpg` `.mpeg` `.ogv`

You can also pass one or more folder paths at launch. For example, on Windows use

```powershell
& "$env:LOCALAPPDATA\Programs\Moonlit\moonlit.exe" "D:\Movies" "D:\Series"
```

English is the default interface language. The **RU / EN** button switches between English and Russian.

## Controls

On Windows, choose a playback mode in the library header. **Efficiency** closes Moonlit’s library view during playback, limits buffering and restores the page when you return. It uses the same picture settings as **Balanced**. **Quality** adds higher-quality scaling and debanding. All three request hardware decoding when supported by the GPU and video format.

| Windows player | Action |
| --- | --- |
| Space | Play or pause |
| Ctrl + I | Show the active decoder and dropped frames |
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
| Windows | `%LOCALAPPDATA%\Promotion Software\Moonlit` |
| Linux | `$XDG_DATA_HOME/Promotion Software/Moonlit` (defaults to `~/.local/share/Promotion Software/Moonlit`) |
| macOS | `~/Library/Application Support/Promotion Software/Moonlit` |

If you previously used Promotion Cinema, Moonlit continues using its data folder when it finds the old database and no new one. On Windows, rerun setup with the media tools checked if scans or playback fail.

## Build from source

Moonlit uses Rust and Wry for the desktop app, SQLite for the library, FFmpeg for media analysis and previews, and mpv for playback.

Install [Rust stable](https://rustup.rs/), Git and the runtime dependencies above. Windows needs Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK. On macOS install Xcode Command Line Tools with `xcode-select --install`. On Ubuntu install `build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libxdo-dev`.

```sh
git clone https://github.com/mdpromotion/moonlit.git
cd moonlit
cargo build --release --locked
```

Run `target/release/moonlit` (with `.exe` on Windows). For an unpackaged Windows build, install WebView2 and put FFmpeg and ffprobe on PATH. Place the matching [libmpv development build](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210) DLL at `target/release/bin/libmpv-2.dll`. The Windows installer includes this DLL when the player is selected.

On Windows, video playback and timeline previews run inside Moonlit using libmpv. If the DLL is absent, Moonlit falls back to external mpv.exe and mpv.com. FFmpeg and ffprobe still run separately for library scans and thumbnails.

See [CONTRIBUTING.md](CONTRIBUTING.md) for tests, packaging and pull requests.

### Windows renderer experiments

Ctrl + I shows the decoder, video output, configured swapchain depth and D3D11VA zero-copy setting, demuxer buffer, GPU passes and drops. The setting does not prove that the driver avoided a copy.

For a single launch from PowerShell, set any of the following environment variables before starting Moonlit. Close the tray instance first. Remove the variables or use a fresh shell to restore the defaults.

| Variable | Accepted values |
| --- | --- |
| MOONLIT_VO | gpu or gpu-next |
| MOONLIT_SWAPCHAIN_DEPTH | 1, 2 or 3 |
| MOONLIT_ZERO_COPY | 1 requests D3D11 and direct decoder surfaces |

Use the same file, window size and workload for each run. Check edges and subtitles for artifacts. Disable zero-copy if the driver shows corruption or playback fails.
