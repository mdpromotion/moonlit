use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::LazyLock};

#[derive(Debug, Serialize, Deserialize)]
pub struct Name {
    pub title: String,
    pub year: Option<u16>,
    pub season: Option<u16>,
    pub episode: Option<u16>,
    pub caption: String,
}

static EP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)(?:^|[^\pL\d])(?:s(?:eason)?[ ._-]*(\d{1,2})[ ._-]*e(?:pisode)?[ ._-]*|(\d{1,2})x|сезон *(\d{1,2})[ ._-]*серия *)(\d{1,3})\b"
).unwrap()
});
static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:19|20)\d{2}\b").unwrap());
static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:\[[^\]]+\][ ._-]*)+").unwrap());
static JUNK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)\b(?:\d{3,4}[pi]|4k|2160|uhd|hdr10?|dvdrip|b[dr]rip|bdrip|bdremux|blu[ -]?ray|remux|web[ -]?(?:dl|rip)|hdtv|amzn|nf|hevc|avc|[hx] ?26[45]|aac|ac3|ddp\d*|dts|multi|rip by|extended|proper|repack)\b"
).unwrap()
});
static SEASON: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(.*?)(?:season|сезон|s) *(\d{1,2})\b").unwrap());
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:e|episode |серия )?(\d{1,3})\b(.*)").unwrap());

fn clean(s: &str) -> String {
    s.replace(['.', '_'], " ")
        .trim_matches(|c: char| c.is_whitespace() || "()[]-–—".contains(c))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn split(s: &str) -> (String, Option<u16>) {
    let s = JUNK.split(s).next().unwrap();
    if let Some(y) = YEAR
        .find_iter(s)
        .filter(|m| !clean(&s[..m.start()]).is_empty())
        .last()
    {
        (clean(&s[..y.start()]), y.as_str().parse().ok())
    } else {
        (clean(s), None)
    }
}
pub fn parse(path: &Path, tag: &str) -> Name {
    let raw = path.file_stem().unwrap_or_default().to_string_lossy();
    let stem = clean(&PREFIX.replace(&raw, ""));
    let parent = |i| {
        clean(
            &path
                .ancestors()
                .nth(i)
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy(),
        )
    };
    let folder = parent(1);
    let tag = tag.replace(['.', '_'], " ");
    let mut season = None;
    let mut episode = None;
    let mut caption = String::new();
    let mut source = stem.clone();
    if let Some(c) = EP.captures(&stem).or_else(|| EP.captures(&tag)) {
        let text = if EP.is_match(&stem) { &stem } else { &tag };
        let m = c.get(0).unwrap();
        source = clean(&text[..m.start()]);
        season = c
            .iter()
            .skip(1)
            .flatten()
            .next()
            .unwrap()
            .as_str()
            .parse()
            .ok();
        episode = c[4].parse().ok();
        caption = clean(JUNK.split(&text[m.end()..]).next().unwrap());
        if let Some(t) = EP.captures(&tag)
            && t[4].parse().ok() == episode
            && let Some(rest) = tag[t.get(0).unwrap().end()..].trim().strip_prefix('(')
            && let Some((name, _)) = rest.rsplit_once(')')
        {
            caption = name.to_owned();
        }
    } else if let (Some(s), Some(e)) = (SEASON.captures(&folder), NUMBER.captures(&stem)) {
        source = clean(&s[1]);
        season = s[2].parse().ok();
        episode = e[1].parse().ok();
        caption = clean(JUNK.split(&e[2]).next().unwrap());
    }
    if source.is_empty() {
        source = SEASON
            .captures(&folder)
            .map_or(folder.clone(), |c| clean(&c[1]));
        if source.is_empty() {
            source = parent(2)
        }
    }
    let (mut title, year) = split(&source);
    if episode.is_none()
        && (title.chars().all(|c| c.is_ascii_digit()) && title.len() != 4
            || matches!(
                title.to_lowercase().as_str(),
                "movie" | "video" | "film" | "фильм" | "main"
            )
            || title.is_empty())
    {
        let tagged = split(&tag).0;
        if !tagged.is_empty() {
            title = tagged
        }
    }
    if episode.is_some() && title.ends_with(" US") {
        title.truncate(title.len() - 3);
    }
    if title.is_empty() {
        title = stem
    }
    Name {
        title,
        year: year.or_else(|| split(&tag).1),
        season,
        episode,
        caption,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn releases() {
        assert_eq!(
            parse(Path::new("[Release] Example.2024.WEB-DL.mkv"), "").title,
            "Example"
        );
        assert_eq!(
            parse(Path::new("movie.mp4"), "Example (2023)").title,
            "Example"
        );
        let n = parse(
            Path::new("Example.US.S01E02.Day.Two.1080p.AMZN.WEB-DL.mkv"),
            "Example 01x02 (Day Two!) - Group",
        );
        assert_eq!(
            (n.title.as_str(), n.season, n.episode, n.caption.as_str()),
            ("Example", Some(1), Some(2), "Day Two!")
        );
        let n = parse(Path::new("The.Movie.2017.BDRip-AVC.RUS.ENG.mkv"), "");
        assert_eq!((n.title.as_str(), n.year), ("The Movie", Some(2017)));
        assert_eq!(parse(Path::new("1917.2019.4K.mp4"), "").title, "1917");
        let n = parse(Path::new("Маяк/Сезон 2/03. Шторм.mkv"), "");
        assert_eq!(
            (n.title.as_str(), n.season, n.episode),
            ("Маяк", Some(2), Some(3))
        );
    }
}
