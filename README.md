<div align="center">

# Moonlit

**A local movie and TV library that remembers where you stopped.**

[Install](#install) · [First run](#first-run) · [Controls](#controls) · [Build from source](#build-from-source) · [Contribute](CONTRIBUTING.md)

</div>

![The library showing a series in progress, watched episodes and hidden previews](docs/screenshots/library.png)

Add your video folders and pick a title. Moonlit groups episodes, saves the current frame and playback position, and carries your audio and subtitle choices across a series. Unwatched episodes after the season premiere have blurred previews.

The library runs locally using **Rust**, **SQLite**, **FFmpeg** and **mpv**. Playback needs no account or media server.

| Movies | Audio and subtitles |
| --- | --- |
| [![Movie grid with watch progress](docs/screenshots/movies.png)](docs/screenshots/movies.png) | [![Track preferences for a series](docs/screenshots/tracks.png)](docs/screenshots/tracks.png) |

*Screenshots show the Windows library interface with fictional titles and sample artwork.*

## Install

Choose a successful run under [GitHub Actions → Build](https://github.com/mdpromotion/moonlit/actions/workflows/build.yml) and download the artifact for your machine. Sign in to GitHub to download artifacts. On Linux and macOS, extract the ZIP to find the application archive and its SHA-256 file. If no builds are available, [build from source](#build-from-source).

| System | Platform | Playback |
| --- | --- | --- |
| Windows 10 / 11 | `windows-x64`, `windows-arm64`, `windows-x86` | Embedded mpv with custom controls |
| Linux (Ubuntu 24.04) | `linux-x64`, `linux-arm64` | Experimental, separate mpv window |
| macOS | `macos-arm64` (Apple silicon), `macos-x64` (Intel) | Experimental, separate mpv window |

### Windows

1. Download and run `moonlit-windows-x64-setup.exe`. Choose `arm64` for Windows on Arm or `x86` for 32-bit Windows.
2. Keep the recommended options checked and click **Install**. If WebView2 is missing, the wizard offers to install it using Microsoft's online installer. The included FFmpeg, ffprobe and mpv run from Moonlit's own `bin` folder. Uncheck a media component only if you already have both of its executables on PATH.
3. Click **Finish** to launch Moonlit. You can reopen it from Start or the optional desktop shortcut.

To update, close Moonlit and run the new installer. Updates and uninstall leave your library intact.

### Linux

On Ubuntu 24.04, run these commands from the extracted artifact directory. Substitute `arm64` for `x64` on ARM machines.

```sh
sudo apt install ffmpeg mpv libgtk-3-0t64 libwebkit2gtk-4.1-0
tar -xzf moonlit-linux-x64.tar.gz
./moonlit
```

### macOS

With [Homebrew](https://brew.sh/) installed, run the following in Terminal. Substitute `x64` for `arm64` on Intel Macs. These builds are unsigned command-line executables. If macOS blocks a downloaded build, you can build it locally from source.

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

You can also pass one or more folder paths at launch. For example, on Windows use

```powershell
& "$env:LOCALAPPDATA\Programs\Moonlit\moonlit.exe" "D:\Movies" "D:\Series"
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
| Windows | `%LOCALAPPDATA%\Promotion Software\Moonlit` |
| Linux | `$XDG_DATA_HOME/Promotion Software/Moonlit` (defaults to `~/.local/share/Promotion Software/Moonlit`) |
| macOS | `~/Library/Application Support/Promotion Software/Moonlit` |

If you previously used Promotion Cinema, Moonlit continues using its data folder when it finds the old database and no new one. On Windows, rerun setup with the media tools checked if scans or playback fail.

## Build from source

Install [Rust stable](https://rustup.rs/), Git and the runtime dependencies above. Windows needs Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK. On macOS install Xcode Command Line Tools with `xcode-select --install`. On Ubuntu install `build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libxdo-dev`.

```sh
git clone https://github.com/mdpromotion/moonlit.git
cd moonlit
cargo build --release --locked
```

Run `target/release/moonlit` (with `.exe` on Windows). For an unpackaged Windows build, install WebView2 and put ffmpeg.exe, ffprobe.exe, mpv.exe and mpv.com on PATH.

See [CONTRIBUTING.md](CONTRIBUTING.md) for tests, packaging and pull requests.
