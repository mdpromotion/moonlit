use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Track {
    pub kind: String,
    pub index: u64,
    pub lang: String,
    pub title: String,
    pub codec: String,
    pub channels: u64,
    pub role: String,
    pub default: bool,
}

fn language(s: &str) -> Option<&'static str> {
    match s {
        "ru" | "rus" | "russian" | "рус" | "русская" | "русский" => Some("ru"),
        "en" | "eng" | "english" | "англ" | "английский" | "английская" => {
            Some("en")
        }
        "uk" | "ukr" | "ukrainian" | "українська" | "укр" => Some("uk"),
        "fr" | "fra" | "fre" | "french" | "français" => Some("fr"),
        "de" | "ger" | "deu" | "german" | "deutsch" => Some("de"),
        "es" | "spa" | "spanish" | "español" => Some("es"),
        "ja" | "jpn" | "japanese" => Some("ja"),
        "it" | "ita" | "italian" => Some("it"),
        "zh" | "chi" | "zho" | "chinese" => Some("zh"),
        "ko" | "kor" | "korean" => Some("ko"),
        _ => None,
    }
}
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}
impl Track {
    pub fn from_stream(s: &Value) -> Option<Self> {
        let kind = s["codec_type"].as_str()?;
        if !matches!(kind, "audio" | "subtitle") {
            return None;
        }
        let tags = &s["tags"];
        let title = tags["title"].as_str().unwrap_or_default().trim().to_owned();
        let lower = title.to_lowercase();
        let tag = tags["language"].as_str().unwrap_or_default().to_lowercase();
        let tag = tag.split(['-', '_']).next().unwrap();
        let lang = language(tag)
            .or_else(|| {
                if matches!(tag, "" | "und" | "unk") {
                    words(&lower).find_map(language)
                } else {
                    None
                }
            })
            .unwrap_or(if tag.is_empty() { "und" } else { tag })
            .to_string();
        let mut roles = Vec::new();
        for (flag, aliases) in [
            (
                "forced",
                &["forced", "форсированные", "форс", "вынужденные"][..],
            ),
            ("hearing_impaired", &["sdh", "cc"]),
            ("comment", &["commentary", "комментарии"]),
            ("visual_impaired", &["тифлокомментарий", "descriptive"]),
        ] {
            if s["disposition"][flag] == 1 || words(&lower).any(|w| aliases.contains(&w)) {
                roles.push(flag)
            }
        }
        Some(Self {
            kind: kind.into(),
            index: s["index"].as_u64()?,
            lang,
            title,
            codec: s["codec_name"].as_str().unwrap_or_default().into(),
            channels: s["channels"].as_u64().unwrap_or_default(),
            role: roles.join(" "),
            default: s["disposition"]["default"] == 1,
        })
    }
    fn identity(&self) -> String {
        let lower = self.title.to_lowercase();
        words(&lower)
            .filter_map(|w| match w {
                "ac3"
                | "eac3"
                | "aac"
                | "dts"
                | "dd"
                | "ddp"
                | "dolby"
                | "digital"
                | "ch"
                | "5"
                | "1"
                | "2"
                | "0"
                | "7"
                | "forced"
                | "форсированные"
                | "sdh"
                | "cc"
                | "full"
                | "полные" => None,
                "дубляж" | "дублированный" | "дублированная" | "dubbed" | "dub" => {
                    Some("dub")
                }
                "многоголосый" | "многоголосая" | "mvo" => Some("mvo"),
                _ if language(w).is_some() => None,
                _ => Some(w),
            })
            .collect()
    }
    pub fn find<'a>(&self, list: &'a [Track]) -> Option<&'a Track> {
        let id = self.identity();
        let mut candidates: Vec<_> = list
            .iter()
            .filter(|t| t.kind == self.kind && t.lang == self.lang && t.role == self.role)
            .collect();
        if !id.is_empty() {
            let exact: Vec<_> = candidates
                .iter()
                .copied()
                .filter(|t| t.identity() == id)
                .collect();
            if exact.is_empty() {
                candidates.retain(|t| {
                    let other = t.identity();
                    other.len() >= 4
                        && id.len() >= 4
                        && (other.contains(&id) || id.contains(&other))
                });
            } else {
                candidates = exact
            }
        } else if candidates.iter().any(|t| t.identity().is_empty()) {
            candidates.retain(|t| t.identity().is_empty());
        }
        let rank = |t: &&Track| {
            (
                t.title.eq_ignore_ascii_case(&self.title),
                t.channels == self.channels,
                t.codec == self.codec,
            )
        };
        candidates.sort_by_key(rank);
        let best = candidates.pop()?;
        if candidates.last().is_some_and(|t| rank(t) == rank(&best)) {
            return None;
        }
        Some(best)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn audio(lang: &str, title: &str, index: u64) -> Track {
        Track::from_stream(&serde_json::json!({"index":index,"codec_type":"audio","tags":{"title":title,"language":lang}})).unwrap()
    }
    #[test]
    fn match_by_metadata() {
        let a = audio("rus", "Russian • Studio A (AC3 5.1)", 1);
        let list = [
            audio("ru", "Studio B", 1),
            audio("und", "Русский Studio A", 3),
        ];
        assert_eq!(a.find(&list).unwrap().index, 3);
        assert!(a.find(&list[..1]).is_none());
        assert!(
            audio("eng", "", 1)
                .find(&[audio("", "English", 2)])
                .is_some()
        );
        assert!(
            audio("en", "", 1)
                .find(&[audio("eng", "Commentary", 1)])
                .is_none()
        );
        assert!(
            audio("ru", "", 1)
                .find(&[audio("rus", "Forced", 1)])
                .is_none()
        );
    }
}
