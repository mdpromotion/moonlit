use crate::{name, tracks::Track};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

pub fn home() -> PathBuf {
    #[cfg(windows)]
    let root = PathBuf::from(env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA"));
    #[cfg(target_os = "macos")]
    let root =
        PathBuf::from(env::var_os("HOME").expect("HOME")).join("Library/Application Support");
    #[cfg(target_os = "linux")]
    let root = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").expect("HOME")).join(".local/share"));
    let vendor = root.join("Promotion Software");
    let legacy = vendor.join("Promotion Cinema");
    let current = vendor.join("Moonlit");
    if !current.join("cinema.sqlite3").exists() && legacy.join("cinema.sqlite3").is_file() {
        return legacy;
    }
    current
}
pub fn tool(name: &str) -> Command {
    #[cfg(not(windows))]
    let name = name.trim_end_matches(".exe").trim_end_matches(".com");
    let local = home().join("bin").join(name);
    #[cfg(windows)]
    let local = env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("bin").join(name))
        .filter(|path| path.is_file())
        .unwrap_or(local);
    let cmd = Command::new(if local.is_file() { local } else { name.into() });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = cmd;
        cmd.creation_flags(0x08000000);
        cmd
    }
    #[cfg(not(windows))]
    cmd
}
pub fn db() -> Result<Connection> {
    fs::create_dir_all(home())?;
    init(Connection::open(home().join("cinema.sqlite3"))?)
}
pub fn init(db: Connection) -> Result<Connection> {
    db.execute_batch("PRAGMA journal_mode=WAL;
        CREATE TABLE IF NOT EXISTS folders(path TEXT PRIMARY KEY);
        CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT);
        CREATE TABLE IF NOT EXISTS media(path TEXT PRIMARY KEY,stamp TEXT,data TEXT);
        CREATE TABLE IF NOT EXISTS progress(path TEXT PRIMARY KEY,seconds REAL,updated INTEGER,done INTEGER);
        CREATE TABLE IF NOT EXISTS resume_frames(path TEXT PRIMARY KEY,seconds REAL,picture TEXT);
        CREATE TABLE IF NOT EXISTS preferences(scope TEXT PRIMARY KEY,data TEXT);")?;
    Ok(db)
}
pub fn russian(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM settings WHERE key='language' AND value='ru')",
        [],
        |r| r.get(0),
    )?)
}
pub fn folders(db: &Connection) -> Result<Vec<String>> {
    Ok(db
        .prepare("SELECT path FROM folders ORDER BY path")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}
#[derive(Serialize, Deserialize)]
pub struct Media {
    pub path: String,
    pub name: name::Name,
    pub scope: String,
    pub tracks: Vec<Track>,
    pub duration: f64,
    info: Value,
    picture: String,
}
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Choices {
    pub audio: Option<Track>,
    pub subtitle: Option<Track>,
    #[serde(default)]
    pub fallback_audio_for: Option<Track>,
    #[serde(default)]
    pub fallback_sub_for: Option<Track>,
}
pub fn save(db: &Connection, scope: &str, pref: &Choices) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO preferences VALUES(?,?)",
        params![scope, serde_json::to_string(pref)?],
    )?;
    Ok(())
}
pub fn pref(db: &Connection, scope: &str) -> Result<Option<Choices>> {
    let raw: Option<String> = db
        .query_row("SELECT data FROM preferences WHERE scope=?", [scope], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(raw.map(|s| serde_json::from_str(&s)).transpose()?)
}
pub fn progress(db: &Connection, path: &str, pos: f64, done: bool) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO progress VALUES(?,?,unixepoch(),?)",
        params![path, pos, done],
    )?;
    Ok(())
}
pub fn history(db: &Connection, path: &str) -> Result<(f64, i64, bool)> {
    Ok(db
        .query_row(
            "SELECT seconds,updated,done FROM progress WHERE path=?",
            [path],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .unwrap_or_default())
}

fn probe(path: &Path) -> Result<Media> {
    let out = tool("ffprobe.exe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,crypto",
            "-of",
            "json",
            "-show_streams",
            "-show_format",
            "-show_chapters",
            "-i",
        ])
        .arg(path)
        .output()
        .context("Missing ffprobe (FFmpeg)")?;
    ensure!(out.status.success(), "Could not read {}", path.display());
    let data: Value = serde_json::from_slice(&out.stdout)?;
    let streams = data["streams"].as_array().context("No streams found")?;
    let v = streams
        .iter()
        .find(|t| t["codec_type"] == "video" && t["disposition"]["attached_pic"] != 1)
        .context("No video stream")?;
    let f = &data["format"];
    let mut tags = serde_json::Map::new();
    if let Some(fields) = f["tags"].as_object() {
        for (k, v) in fields {
            tags.insert(k.to_lowercase(), v.clone());
        }
    }
    let tags = Value::Object(tags);
    let mut name = name::parse(path, tags["title"].as_str().unwrap_or_default());
    if let Some(show) = tags["show"]
        .as_str()
        .or(tags["tvshow"].as_str())
        .filter(|s| !s.trim().is_empty())
        && let Some(number) = tags["episode_sort"]
            .as_str()
            .or(tags["episode_id"].as_str())
            .and_then(|s| s.parse().ok())
            .or(name.episode)
    {
        name.title = show.to_string();
        name.episode = Some(number);
        name.season = tags["season_number"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .or(name.season)
            .or(Some(1));
        if name.caption.is_empty() {
            name.caption = tags["title"].as_str().unwrap_or_default().to_owned();
        }
    }
    if name.year.is_none() {
        name.year = tags["date"]
            .as_str()
            .and_then(|s| s.get(..4))
            .and_then(|s| s.parse().ok());
    }
    let duration = f["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.)
        .unwrap_or_default();
    let scope = if name.episode.is_some() {
        format!("show:{}", name.title.to_lowercase())
    } else {
        path.display().to_string()
    };
    let picture = frame(path, duration * 0.22, v["index"].as_u64());
    let info = json!({"width":v["width"],"height":v["height"],"codec":v["codec_name"],"fps":v["avg_frame_rate"],
        "color":v["color_transfer"],"size":f["size"],"bitrate":f["bit_rate"],"chapters":data["chapters"].as_array().map(Vec::len),
        "summary":tags["description"].as_str().or(tags["synopsis"].as_str()),"genre":tags["genre"],"director":tags["director"],"video_index":v["index"]});
    Ok(Media {
        path: path.display().to_string(),
        name,
        scope,
        tracks: streams.iter().filter_map(Track::from_stream).collect(),
        duration,
        info,
        picture,
    })
}
fn frame(path: &Path, seconds: f64, index: Option<u64>) -> String {
    let stream = index.map_or_else(|| "0:V:0".to_owned(), |i| format!("0:{i}"));
    tool("ffmpeg.exe")
        .args([
            "-v",
            "error",
            "-nostdin",
            "-protocol_whitelist",
            "file,crypto",
            "-ss",
            &format!("{seconds:.2}"),
            "-i",
        ])
        .arg(path)
        .args([
            "-map",
            &stream,
            "-frames:v",
            "1",
            "-vf",
            "scale=800:-2",
            "-c:v",
            "mjpeg",
            "-q:v",
            "4",
            "-f",
            "image2pipe",
            "-",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| STANDARD.encode(o.stdout))
        .unwrap_or_default()
}
pub fn capture_resume(db: &Connection, m: &Media) -> Result<()> {
    let (pos, _, done) = history(db, &m.path)?;
    if done || pos < 0.5 {
        db.execute("DELETE FROM resume_frames WHERE path=?", [&m.path])?;
    } else if !db.query_row(
        "SELECT EXISTS(SELECT 1 FROM resume_frames WHERE path=? AND abs(seconds-?)<0.5)",
        params![m.path, pos],
        |r| r.get::<_, bool>(0),
    )? {
        let picture = frame(Path::new(&m.path), pos, m.info["video_index"].as_u64());
        if !picture.is_empty() {
            db.execute(
                "INSERT OR REPLACE INTO resume_frames VALUES(?,?,?)",
                params![m.path, pos, picture],
            )?;
        }
    }
    Ok(())
}
pub fn load(db: &Connection, path: &Path) -> Result<Media> {
    let meta = path.metadata()?;
    let stamp = format!(
        "v2:{}:{:?}",
        meta.len(),
        meta.modified()?.duration_since(UNIX_EPOCH)?
    );
    let key = path.display().to_string();
    let cached: Option<String> = db
        .query_row(
            "SELECT data FROM media WHERE path=? AND stamp=?",
            params![key, stamp],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(raw) = cached
        && let Ok(item) = serde_json::from_str(&raw)
    {
        return Ok(item);
    }
    let item = probe(path)?;
    db.execute("DELETE FROM resume_frames WHERE path=?", [&key])?;
    db.execute(
        "INSERT OR REPLACE INTO media VALUES(?,?,?)",
        params![key, stamp, serde_json::to_string(&item)?],
    )?;
    Ok(item)
}
pub fn scan(db: &Connection, mut emit: impl FnMut(Value)) -> Result<()> {
    let roots = folders(db)?;
    emit(json!({"roots":roots}));
    let mut seen = std::collections::HashSet::new();
    for root in roots {
        for entry in walkdir::WalkDir::new(root).sort_by_file_name() {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    emit(json!({"error":e.to_string()}));
                    continue;
                }
            };
            let path = entry.path();
            if !entry.file_type().is_file()
                || !matches!(
                    path.extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase()
                        .as_str(),
                    "mkv"
                        | "mp4"
                        | "avi"
                        | "mov"
                        | "m4v"
                        | "ts"
                        | "m2ts"
                        | "webm"
                        | "wmv"
                        | "flv"
                        | "mpg"
                        | "mpeg"
                        | "ogv"
                )
                || !seen.insert(path.to_owned())
            {
                continue;
            }
            match load(db, path) {
                Ok(m) => emit(item_event(db, &m)?),
                Err(e) => emit(json!({"error":e.to_string()})),
            }
        }
    }
    Ok(())
}
pub fn item_event(db: &Connection, m: &Media) -> Result<Value> {
    let history = history(db, &m.path)?;
    let resume: Option<String> = db
        .query_row(
            "SELECT picture FROM resume_frames WHERE path=? AND abs(seconds-?)<1",
            params![m.path, history.0],
            |r| r.get(0),
        )
        .optional()?;
    Ok(
        json!({"media":m,"history":history,"resume":resume,"prefs":pref(db,&m.scope)?,"selection":crate::player::selection(db,m)?}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playback_state_round_trip() {
        let db = init(Connection::open_in_memory().unwrap()).unwrap();
        save(&db, "show", &Choices::default()).unwrap();
        assert!(pref(&db, "show").unwrap().unwrap().subtitle.is_none());
        progress(&db, "a", 13.75, false).unwrap();
        assert_eq!(history(&db, "a").unwrap().0, 13.75);
        assert_eq!(history(&db, "b").unwrap().0, 0.);
    }
}
