//! Lyrics from a `.lrc`/`.txt` file next to the track, the track's tags, or
//! (only when the user turns it on) the free LRCLIB service.

use super::models::Track;
use lofty::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Line {
    /// Seconds; None for plain lyrics.
    pub time: Option<f64>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    pub synced: bool,
    pub source: &'static str,
    pub lines: Vec<Line>,
}

pub fn local(track: &Path) -> Option<(String, &'static str)> {
    for ext in ["lrc", "txt"] {
        if let Ok(bytes) = std::fs::read(track.with_extension(ext)) {
            let text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
            if !text.trim().is_empty() {
                return Some((text, "file"));
            }
        }
    }
    let tagged = lofty::read_from_path(track).ok()?;
    tagged
        .tags()
        .iter()
        .find_map(|t| t.get_string(ItemKey::Lyrics).or_else(|| t.get_string(ItemKey::UnsyncLyrics)))
        .filter(|t| !t.trim().is_empty())
        .map(|t| (t.to_string(), "tags"))
}

/// File name for downloaded lyrics: "Artist - Title (Album)".
fn file_name(t: &Track) -> String {
    let name: String = format!("{} - {} ({})", t.artist, t.title, t.album)
        .chars()
        .map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '_' } else { c })
        .take(150)
        .collect();
    name.trim().to_string()
}

/// Lyrics downloaded earlier, from the app's own lyrics folder.
pub fn saved(dir: &Path, t: &Track) -> Option<String> {
    let name = file_name(t);
    ["lrc", "txt"].iter().find_map(|ext| std::fs::read_to_string(dir.join(format!("{name}.{ext}"))).ok())
}

/// Keeps downloaded lyrics in the app's folder, never next to the music.
pub fn save(dir: &Path, t: &Track, text: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let ext = if parse(text, "").synced { "lrc" } else { "txt" };
    std::fs::write(dir.join(format!("{}.{ext}", file_name(t))), text)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibReply {
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

/// Ok(None) means the service has no lyrics for this track. Songs with guests
/// are often listed under the main artist only, so that is tried first.
pub fn online(base: &str, t: &Track) -> Result<Option<String>, String> {
    let main = super::scan::main_artist(&t.artist);
    match lookup(base, t, &main)? {
        None if main != t.artist => lookup(base, t, &t.artist.replace("; ", ", ")),
        found => Ok(found),
    }
}

fn lookup(base: &str, t: &Track, artist: &str) -> Result<Option<String>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(12)))
        .http_status_as_error(false)
        .user_agent(crate::USER_AGENT)
        .build()
        .into();
    let mut res = agent
        .get(format!("{base}/api/get"))
        .query("track_name", &t.title)
        .query("artist_name", artist)
        .query("album_name", &t.album)
        .query("duration", (t.duration_ms / 1000).to_string())
        .call()
        .map_err(|e| format!("Could not reach LRCLIB: {e}"))?;
    match res.status().as_u16() {
        200 => {}
        404 => return Ok(None),
        s => return Err(format!("LRCLIB answered with status {s}")),
    }
    let body = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let r: LrclibReply = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    Ok(r.synced_lyrics.or(r.plain_lyrics).filter(|s| !s.trim().is_empty()))
}

/// Parses LRC. Text without any timestamps becomes plain lyrics.
pub fn parse(text: &str, source: &'static str) -> Lyrics {
    let mut timed = Vec::new();
    let mut plain = Vec::new();
    let mut offset = 0.0;
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        let mut header = false;
        while let Some((inside, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(t) = timestamp(inside) {
                times.push(t);
            } else if let Some((k, v)) = inside.split_once(':').filter(|(k, _)| is_header(k)) {
                header = true;
                if k.eq_ignore_ascii_case("offset") {
                    offset = v.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
                }
            } else {
                break; // "[Chorus]" is text, not a tag
            }
            rest = after.trim_start();
        }
        if !times.is_empty() {
            let clean = strip_word_times(rest);
            timed.extend(times.into_iter().map(|t| (t, clean.clone())));
        } else if !header {
            plain.push(rest.to_string());
        }
    }
    if timed.is_empty() {
        let lines = plain.into_iter().map(|text| Line { time: None, text }).collect();
        return Lyrics { synced: false, source, lines };
    }
    timed.sort_by(|a, b| a.0.total_cmp(&b.0));
    // A positive offset means the lyrics should appear earlier.
    let lines = timed.into_iter().map(|(t, text)| Line { time: Some((t - offset).max(0.0)), text }).collect();
    Lyrics { synced: true, source, lines }
}

fn is_header(key: &str) -> bool {
    ["ar", "ti", "al", "au", "by", "la", "length", "offset", "re", "ve", "tool", "#"]
        .iter()
        .any(|k| k.eq_ignore_ascii_case(key.trim()))
}

/// "mm:ss", "mm:ss.xx" or "mm:ss:xx" -> seconds.
fn timestamp(s: &str) -> Option<f64> {
    let (m, rest) = s.split_once(':')?;
    let sec = rest.replace(':', ".");
    if !m.chars().chain(sec.chars()).all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    Some(m.parse::<f64>().ok()? * 60.0 + sec.parse::<f64>().ok()?)
}

/// Removes enhanced-LRC word times such as `<00:12.30>`.
fn strip_word_times(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        match rest[i + 1..].split_once('>') {
            Some((inside, after)) if timestamp(inside).is_some() => rest = after,
            _ => {
                out.push('<');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lyrics() {
        let l = parse("[ar:Someone]\n[offset:500]\n[00:10.50][00:30.50]Again\n[00:20.5]<00:20.50>Word <00:21.00>by word", "file");
        assert!(l.synced);
        let got: Vec<_> = l.lines.iter().map(|l| (l.time.unwrap(), l.text.as_str())).collect();
        assert_eq!(got, [(10.0, "Again"), (20.0, "Word by word"), (30.0, "Again")]);
    }

    #[test]
    fn keeps_plain_lyrics_and_section_names() {
        let l = parse("[Chorus]\nFirst line\n\nSecond", "tags");
        assert!(!l.synced);
        let got: Vec<_> = l.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(got, ["[Chorus]", "First line", "", "Second"]);
    }
}
