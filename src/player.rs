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
    let script = home().join("cinema.lua");
    std::fs::write(&script, include_str!("cinema.lua"))?;
    let preview = home().join("preview.lua");
    std::fs::write(&preview, include_str!("preview.lua"))?;
    let mut child = tool("mpv.com")
        .env("CINEMA_MPV", tool("mpv.exe").get_program())
        .env("CINEMA_PREVIEW", preview)
        .env("CINEMA_STANDALONE", if cfg!(windows) { "0" } else { "1" })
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
            "--hwdec=auto-safe",
            "--title=Promotion Cinema — ${media-title}",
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
        .arg(format!("--script={}", script.display()))
        .arg(format!(
            "--script-opts=cinema-aid={aid},cinema-sid={sid},cinema-ru={ru}"
        ))
        .arg(format!("--start={start:.3}"))
        .args(options)
        .arg("--")
        .arg(&m.path)
        .stdout(Stdio::piped())
        .spawn()
        .context("Missing mpv")?;
    let mut ready = false;
    let mut complete = false;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line?;
        let Some((key, value)) = line
            .split_once("PC:")
            .and_then(|(_, s)| s.trim().split_once(':'))
        else {
            continue;
        };
        match key {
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
