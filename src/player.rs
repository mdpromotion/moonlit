use crate::{library::*, tracks::Track};
use anyhow::{Context, Result, ensure};
use rusqlite::Connection;
use std::{
    io::{BufRead, BufReader},
    process::Stdio,
};

fn resolve(saved: &Option<Track>, tracks: &[Track], same_file: bool) -> i64 {
    let Some(t) = saved else { return -1 };
    let direct = tracks.iter().find(|x| same_file && *x == t);
    direct
        .or_else(|| t.find(tracks))
        .map_or(-2, |x| x.index as i64)
}

// A substitute belongs to this file. Keep looking for the original on later episodes.
struct Selection {
    index: i64,
    local_only: bool,
}
fn select(wanted: &Option<Track>, previous: Option<&Option<Track>>, tracks: &[Track]) -> Selection {
    let index = resolve(wanted, tracks, previous == Some(wanted));
    if index == -2 {
        return Selection {
            index: previous.map_or(-2, |p| resolve(p, tracks, true)),
            local_only: true,
        };
    }
    Selection {
        index,
        local_only: false,
    }
}

pub fn play(
    db: &Connection,
    m: &Media,
    restart: bool,
    hwnd: isize,
    send: impl Fn(&str),
) -> Result<()> {
    let title = if let (Some(s), Some(e)) = (m.name.season, m.name.episode) {
        format!("{}   ·   S{s:02}E{e:02}   {}", m.name.title, m.name.caption)
    } else {
        m.name.title.clone()
    };
    let mode = if hwnd == 0 {
        "--fullscreen".to_owned()
    } else {
        format!("--wid={hwnd}")
    };
    session_events(
        db,
        m,
        restart,
        &[&mode, &format!("--force-media-title={title}")],
        send,
    )
}

fn prepare(db: &Connection, m: &Media) -> Result<(Choices, Choices, Selection, Selection)> {
    let default = |kind: &str| {
        m.tracks
            .iter()
            .find(|t| t.kind == kind && t.default)
            .cloned()
    };
    let saved = pref(db, &m.scope)?;
    let choices = saved.clone().unwrap_or_else(|| Choices {
        audio: m
            .tracks
            .iter()
            .find(|t| t.kind == "audio" && t.lang == "en" && t.role.is_empty())
            .cloned()
            .or_else(|| default("audio"))
            .or_else(|| m.tracks.iter().find(|t| t.kind == "audio").cloned()),
        subtitle: default("subtitle"),
        ..Default::default()
    });
    let previous = if saved.is_none() {
        Some(choices.clone())
    } else {
        pref(db, &m.path)?
    };
    let audio = select(
        &choices.audio,
        previous
            .as_ref()
            .filter(|p| p.audio == choices.audio || p.fallback_audio_for == choices.audio)
            .map(|p| &p.audio),
        &m.tracks,
    );
    let subs = select(
        &choices.subtitle,
        previous
            .as_ref()
            .filter(|p| p.subtitle == choices.subtitle || p.fallback_sub_for == choices.subtitle)
            .map(|p| &p.subtitle),
        &m.tracks,
    );
    Ok((choices.clone(), previous.unwrap_or(choices), audio, subs))
}
pub fn selection(db: &Connection, m: &Media) -> Result<[i64; 2]> {
    let (_, _, a, s) = prepare(db, m)?;
    Ok([a.index, s.index])
}
pub fn choose(db: &Connection, m: &Media, kind: &str, index: i64) -> Result<()> {
    let (mut prefs, mut local, _, _) = prepare(db, m)?;
    let track = if index == -1 {
        None
    } else {
        Some(
            m.tracks
                .iter()
                .find(|t| t.kind == kind && t.index as i64 == index)
                .context("Track unavailable")?
                .clone(),
        )
    };
    match kind {
        "audio" => {
            prefs.audio = track.clone();
            local.audio = track;
            local.fallback_audio_for = None;
        }
        "subtitle" => {
            prefs.subtitle = track.clone();
            local.subtitle = track;
            local.fallback_sub_for = None;
        }
        _ => anyhow::bail!("Unknown track type"),
    }
    let tx = db.unchecked_transaction()?;
    if m.path != m.scope {
        save(&tx, &m.path, &local)?
    }
    save(&tx, &m.scope, &prefs)?;
    tx.commit()?;
    Ok(())
}
#[cfg(test)]
fn session(db: &Connection, m: Media, restart: bool, options: &[&str]) -> Result<()> {
    session_events(db, &m, restart, options, |_| {})
}

fn valid_option(key: &str, value: &str) -> bool {
    match key {
        "mode" => matches!(value, "balanced" | "efficiency" | "quality"),
        "adaptive" | "stats" => matches!(value, "0" | "1"),
        "speed" | "zoom" => {
            let range = if key == "speed" {
                0.25..=3.0
            } else {
                -1.0..=1.0
            };
            value.parse::<f64>().is_ok_and(|v| range.contains(&v))
        }
        _ => false,
    }
}

pub fn profile(db: &Connection) -> Result<String> {
    let mode: String = db.query_row(
        "SELECT coalesce((SELECT value FROM settings WHERE key='player.mode'),'balanced')",
        [],
        |row| row.get(0),
    )?;
    Ok(match mode.as_str() {
        "gaming" => "efficiency".into(),
        value if valid_option("mode", value) => mode,
        _ => "balanced".into(),
    })
}

fn player_options(db: &Connection) -> Result<String> {
    let mut stmt =
        db.prepare("SELECT substr(key,8),value FROM settings WHERE key LIKE 'player.%' AND key != 'player.mode'")?;
    let mut rows = stmt.query([])?;
    let mut options = String::new();
    while let Some(row) = rows.next()? {
        let (key, value): (String, String) = (row.get(0)?, row.get(1)?);
        if valid_option(&key, &value) {
            options.push_str(&format!(",cinema-{key}={value}"));
        }
    }
    Ok(options)
}

pub fn save_option(db: &Connection, key: &str, value: &str) -> Result<()> {
    if valid_option(key, value) {
        db.execute(
            "INSERT OR REPLACE INTO settings(key,value) VALUES (?,?)",
            [format!("player.{key}"), value.to_owned()],
        )?;
    }
    Ok(())
}

fn render_options(vo: &str, depth: &str, zero_copy: &str) -> Vec<String> {
    let mut args = Vec::new();
    if matches!(vo, "gpu" | "gpu-next") {
        args.push(format!("--vo={vo}"));
    }
    if matches!(depth, "1" | "2" | "3") {
        args.push(format!("--swapchain-depth={depth}"));
    }
    if zero_copy == "1" {
        args.extend(
            [
                "--gpu-api=d3d11",
                "--gpu-context=d3d11",
                "--d3d11va-zero-copy=yes",
            ]
            .map(String::from),
        );
    }
    args
}

fn session_events(
    db: &Connection,
    m: &Media,
    restart: bool,
    options: &[&str],
    send: impl Fn(&str),
) -> Result<()> {
    let (pos, _, done) = history(db, &m.path)?;
    let start = if restart || done { 0. } else { pos };
    let saved = pref(db, &m.scope)?;
    let (mut choices, mut local, mut audio, mut subs) = prepare(db, m)?;
    let (aid, sid) = (audio.index, subs.index);
    let ru = i32::from(russian(db)?);
    let preferences = player_options(db)?;
    let profile = profile(db)?;
    let script = home().join("cinema.lua");
    std::fs::write(&script, include_str!("cinema.lua"))?;
    let preview = home().join("preview.lua");
    std::fs::write(&preview, include_str!("preview.lua"))?;
    let hwdec = if cfg!(windows) {
        "--hwdec=d3d11va,auto-safe"
    } else {
        "--hwdec=auto-safe"
    };
    let buffers: &[&str] = if cfg!(windows) && profile == "efficiency" {
        &[
            "--swapchain-depth=1",
            "--demuxer-max-bytes=32MiB",
            "--demuxer-max-back-bytes=8MiB",
        ]
    } else {
        &[]
    };
    let mut command = tool("mpv.com");
    command
        .args([
            "--no-config",
            "--pause",
            "--no-ytdl",
            "--no-resume-playback",
            "--no-sub-auto",
            "--no-audio-file-auto",
            "--no-input-terminal",
            "--input-doubleclick-time=250",
            "--no-msg-color",
            "--msg-level=all=no,cinema=info",
            "--cursor-autohide=900",
            "--osd-bar=no",
            hwdec,
            "--title=Moonlit — ${media-title}",
        ])
        .args(if cfg!(windows) {
            &[
                "--no-window-dragging",
                "--no-osc",
                "--no-border",
                "--no-title-bar",
            ][..]
        } else {
            &["--osc", "--osd-bar"]
        })
        .args(buffers)
        .arg(format!("--script={}", script.display()))
        .arg(format!(
            "--script-opts=cinema-aid={aid},cinema-sid={sid},cinema-ru={ru},cinema-mode={profile}{preferences}"
        ))
        .arg(format!("--start={start:.3}"))
        .args(options);
    if cfg!(windows) {
        let setting = |key| std::env::var(key).unwrap_or_default();
        command.args(render_options(
            &setting("MOONLIT_VO"),
            &setting("MOONLIT_SWAPCHAIN_DEPTH"),
            &setting("MOONLIT_ZERO_COPY"),
        ));
    }
    let mut ready = false;
    let mut complete = false;
    let mut receive = |line: &str| -> Result<()> {
        let Some((key, value)) = line
            .split_once("PC:")
            .and_then(|(_, s)| s.trim().split_once(':'))
        else {
            return Ok(());
        };
        match key {
            "option" => {
                if let Some((name, value)) = value.split_once('=') {
                    save_option(db, name, value)?;
                }
            }
            "ready" => {
                ready = true;
                send(key)
            }
            "toggle" | "window" | "focus" => send(key),
            key if key.starts_with("chrome-") => send(key),
            "pos" if !complete => progress(db, &m.path, value.parse()?, false)?,
            "done" => {
                complete = true;
                progress(db, &m.path, 0., true)?;
            }
            "aid" | "sid" => {
                let index: i64 = value.parse()?;
                let track = m.tracks.iter().find(|t| t.index as i64 == index).cloned();
                let (file_choice, shared, selection) = if key == "aid" {
                    (&mut local.audio, &mut choices.audio, &mut audio)
                } else {
                    (&mut local.subtitle, &mut choices.subtitle, &mut subs)
                };
                *file_choice = track.clone();
                if key == "aid" {
                    local.fallback_audio_for = if selection.local_only {
                        shared.clone()
                    } else {
                        None
                    };
                } else {
                    local.fallback_sub_for = if selection.local_only {
                        shared.clone()
                    } else {
                        None
                    };
                }
                if m.scope == m.path
                    || (!selection.local_only && (saved.is_none() || index != selection.index))
                {
                    *shared = track;
                    save(db, &m.scope, &choices)?;
                }
                selection.index = index;
                save(db, &m.path, &local)?;
            }
            _ => {}
        }
        Ok(())
    };
    #[cfg(windows)]
    if let Some(api) = crate::libmpv::load()? {
        api.play(&command, &m.path, &preview, &mut receive)?;
        ensure!(ready, "libmpv could not play this file");
        return Ok(());
    }

    let mut child = command
        .env("CINEMA_MPV", tool("mpv.exe").get_program())
        .env("CINEMA_PREVIEW", preview)
        .env("CINEMA_STANDALONE", if cfg!(windows) { "0" } else { "1" })
        .arg("--")
        .arg(&m.path)
        .stdout(Stdio::piped())
        .spawn()
        .context("Missing mpv")?;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        receive(&line?)?;
    }
    ensure!(
        child.wait()?.success() && ready,
        "mpv could not play this file"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renderer_experiments_are_opt_in() {
        assert!(render_options("", "", "").is_empty());
        assert!(render_options("null", "0", "yes").is_empty());
        assert_eq!(
            render_options("gpu", "3", "0"),
            ["--vo=gpu", "--swapchain-depth=3"]
        );
        assert_eq!(
            render_options("gpu-next", "2", "1"),
            [
                "--vo=gpu-next",
                "--swapchain-depth=2",
                "--gpu-api=d3d11",
                "--gpu-context=d3d11",
                "--d3d11va-zero-copy=yes"
            ]
        );
    }

    #[test]
    fn playback_options_round_trip() -> Result<()> {
        let db = init(Connection::open_in_memory()?)?;
        assert_eq!(player_options(&db)?, "");
        assert_eq!(profile(&db)?, "balanced");
        for (key, value) in [
            ("adaptive", "0"),
            ("stats", "1"),
            ("speed", "1.25"),
            ("zoom", "-0.15"),
        ] {
            save_option(&db, key, value)?;
            assert!(player_options(&db)?.contains(&format!(",cinema-{key}={value}")));
        }
        let before = player_options(&db)?;
        for (key, value) in [
            ("mode", "quality,cinema-ru=1"),
            ("speed", "NaN"),
            ("zoom", "2"),
            ("stats", "yes"),
            ("language", "ru"),
        ] {
            save_option(&db, key, value)?;
        }
        assert_eq!(player_options(&db)?, before);
        assert_eq!(profile(&db)?, "balanced");
        save_option(&db, "mode", "quality")?;
        assert_eq!(profile(&db)?, "quality");
        db.execute(
            "UPDATE settings SET value='gaming' WHERE key='player.mode'",
            [],
        )?;
        assert_eq!(profile(&db)?, "efficiency");
        save_option(&db, "mode", "efficiency")?;
        assert_eq!(profile(&db)?, "efficiency");
        assert!(!player_options(&db)?.contains("cinema-mode"));
        Ok(())
    }
    #[test]
    #[ignore = "requires mpv, ffmpeg and a multi-track file in CINEMA_TEST_VIDEO"]
    fn live_switch_then_resume() -> Result<()> {
        let path = std::env::var("CINEMA_TEST_VIDEO")?;
        let db = init(Connection::open_in_memory()?)?;
        let file = std::path::Path::new(&path);
        let m = load(&db, file)?;
        let scope = m.scope.clone();
        let script = std::env::current_dir()?.join("tests/switch.lua");
        session(
            &db,
            m,
            false,
            &[
                "--vo=null",
                "--ao=null",
                &format!("--script={}", script.display()),
            ],
        )?;
        let saved = pref(&db, &scope)?.unwrap();
        assert_eq!(saved.audio.unwrap().index, 2);
        assert_eq!(saved.subtitle.unwrap().index, 4);
        let pos = history(&db, &path)?.0;
        assert!((120.0..125.0).contains(&pos), "stopped at {pos}");
        let script = std::env::current_dir()?.join("tests/resume.lua");
        session(
            &db,
            load(&db, file)?,
            false,
            &[
                "--vo=null",
                "--ao=null",
                &format!("--script={}", script.display()),
            ],
        )?;
        assert!(history(&db, &path)?.0 > pos);
        Ok(())
    }
    #[cfg(windows)]
    #[test]
    #[ignore = "requires bin/libmpv-2.dll and a short CINEMA_TEST_CLIP"]
    fn embedded_eof_marks_complete() -> Result<()> {
        ensure!(crate::libmpv::load()?.is_some(), "libmpv is required");
        let path = std::env::var("CINEMA_TEST_CLIP")?;
        let db = init(Connection::open_in_memory()?)?;
        let media = load(&db, std::path::Path::new(&path))?;
        save_option(&db, "mode", "efficiency")?;
        session(&db, media, true, &["--vo=null", "--ao=null"])?;
        let (position, _, done) = history(&db, &path)?;
        assert!(done);
        assert_eq!(position, 0.);
        Ok(())
    }

    #[test]
    fn missing_version_needs_a_choice_then_uses_file_override() {
        let track = |title: &str| {
            Track::from_stream(
                &serde_json::json!({"index":4,"codec_type":"subtitle","tags":{"language":"eng","title":title}}),
            )
        };
        let preferred = track("SDH");
        let plain = track("");
        let available = [plain.clone().unwrap()];
        assert_eq!(select(&preferred, None, &available).index, -2);
        let choice = select(&preferred, Some(&plain), &available);
        assert!(choice.local_only);
        assert_eq!(choice.index, 4);
        assert_eq!(select(&preferred, Some(&None), &available).index, -1);
        assert!(!select(&preferred, None, &[preferred.clone().unwrap()]).local_only);
    }
}
