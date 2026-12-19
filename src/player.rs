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

pub fn play(db: &Connection, m: Media, restart: bool) -> Result<()> {
    let (pos, _, done) = history(db, &m.path)?;
    let start = if restart || done { 0. } else { pos };
    let default = |kind: &str| {
        m.tracks
            .iter()
            .find(|t| t.kind == kind && t.default)
            .cloned()
    };
    let mut choices = pref(db, &m.scope)?.unwrap_or_else(|| Choices {
        audio: default("audio").or_else(|| m.tracks.iter().find(|t| t.kind == "audio").cloned()),
        subtitle: default("subtitle"),
    });
    let same = m.scope == m.path
        || pref(db, &m.path)?
            .is_some_and(|p| p.audio == choices.audio && p.subtitle == choices.subtitle);
    let aid = resolve(&choices.audio, &m.tracks, same);
    let sid = resolve(&choices.subtitle, &m.tracks, same);
    let script = home().join("cinema.lua");
    std::fs::write(&script, include_str!("cinema.lua"))?;
    let mut child = tool("mpv.com")
        .args([
            "--no-config",
            "--pause",
            "--no-ytdl",
            "--no-resume-playback",
            "--no-sub-auto",
            "--no-audio-file-auto",
            "--no-input-terminal",
            "--no-msg-color",
            "--msg-level=all=no,cinema=info",
            "--autofit=88%x86%",
            "--hwdec=auto-safe",
            "--title=Promotion Cinema — ${media-title}",
        ])
        .arg(format!("--script={}", script.display()))
        .arg(format!("--script-opts=cinema-aid={aid},cinema-sid={sid}"))
        .arg(format!("--start={start:.3}"))
        .arg("--")
        .arg(&m.path)
        .stdout(Stdio::piped())
        .spawn()
        .context("Не найден mpv.com")?;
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
            "ready" => ready = true,
            "pos" if !complete => progress(db, &m.path, value.parse()?, false)?,
            "done" => {
                complete = true;
                progress(db, &m.path, 0., true)?;
            }
            "aid" | "sid" => {
                let index: i64 = value.parse()?;
                let track = m.tracks.iter().find(|t| t.index as i64 == index).cloned();
                if key == "aid" {
                    choices.audio = track
                } else {
                    choices.subtitle = track
                }
                save(db, &m.scope, &choices)?;
                save(db, &m.path, &choices)?;
            }
            _ => {}
        }
    }
    ensure!(
        child.wait()?.success() && ready,
        "mpv не смог воспроизвести файл"
    );
    Ok(())
}
