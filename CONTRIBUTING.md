# Contributing to Moonlit

Start with the [build instructions](README.md#build-from-source). Use stable Rust and Node.js 22 or newer for the UI tests. No npm install is required.

## Work on a change

1. Fork the repository and create a branch from `main`.
2. Reproduce the issue with a small local library. Use synthetic media or files you have permission to share.
3. Keep changes focused. Add a regression test when fixing a bug and update the README if controls or setup change.

| Area | Files |
| --- | --- |
| Window lifecycle and UI messages | `src/main.rs`, `src/index.html` |
| Windows tray and window shadow | `src/tray.rs`, `src/shadow.rs` |
| Scanning, SQLite and title parsing | `src/library.rs`, `src/name.rs` |
| Playback, preferences and track matching | `src/player.rs`, `src/tracks.rs` |
| mpv events, Windows controls and previews | `src/cinema.lua`, `src/preview.lua` |

Use English for documentation, comments and default UI labels. Keep the optional Russian translations in sync. Preserve support for multilingual filenames and track metadata.

## Check your work

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node tests/library.cjs
```

The default Rust tests skip interactive window checks and real playback. On Windows, run the following tests individually in an interactive desktop session. They create windows and may change focus.

```powershell
cargo test --locked video_recovers_keyboard_focus -- --ignored
cargo test --locked fullscreen_covers_monitor_and_restores_window -- --ignored
```

For the playback test, set `CINEMA_TEST_VIDEO` to an absolute path to a video longer than 125 seconds. The file must contain one video stream, two audio streams and two subtitle streams in that order. Run `cargo test --locked live_switch_then_resume -- --ignored`. It uses mpv and FFmpeg to check that the second audio and subtitle tracks and the playback position survive a restart.

For UI changes, try an empty library, a movie and a partially watched series. Check the English interface, the language switch, keyboard navigation and a narrow window. For playback changes, check both embedded Windows playback and standalone mpv where possible.

## Package a build

Open [Actions → Build](https://github.com/mdpromotion/moonlit/actions/workflows/build.yml) and click **Run workflow**. All seven targets are checked by default. Leave at least one checked. For example, to build only Linux and macOS, clear the three Windows checkboxes and click **Run workflow**.

The [test workflow](.github/workflows/tests.yml) runs after a pull request merges into main. Linux and macOS archives preserve executable permissions and include a SHA-256 sidecar. Windows artifacts are standalone Inno Setup installers.

For example, to package Windows ARM64, install Inno Setup 6.4+ or 7, 7-Zip, the Visual Studio ARM64 C++ build tools and Windows SDK, then run

```powershell
$target = 'aarch64-pc-windows-msvc'
rustup target add $target
cargo build --release --locked --target $target
.\scripts\package-windows.ps1 -Target $target
```

Find the installer in `target/dist`. Packaging checks the application architecture, verifies the Microsoft WebView2 bootstrapper signature and checks SHA-256 hashes for mpv and FFmpeg. The x64 and ARM64 FFmpeg builds use the latest GitHub release digest. Keep generated binaries and local databases out of Git.

## Report a bug or open a pull request

Include your OS, CPU architecture, reproduction steps, expected behavior and actual result. For playback problems include the mpv and FFmpeg versions. Remove private paths and personal media from logs and screenshots.

In a pull request, summarize the user-visible change, list the checks you ran and identify platforms you could not verify. Include before-and-after screenshots for visual changes.
