use super::{covers, db, models::*};
use lofty::prelude::*;
use rayon::prelude::*;
use rusqlite::Connection;
use std::collections::HashSet;
use std::path::Path;
use std::time::{Instant, UNIX_EPOCH};
use walkdir::WalkDir;

pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "m4a", "mp4", "alac", "aac", "ogg", "oga", "opus", "wav", "aif", "aiff", "aifc"];

const BATCH: usize = 500;

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

struct FileInfo {
    path: String,
    mtime: i64,
    size: i64,
}

fn collect_files(root: &Path) -> Vec<FileInfo> {
    WalkDir::new(root)
        .follow_links(true)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && is_audio(e.path()))
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            let mtime = md.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
            Some(FileInfo { path: e.path().to_string_lossy().into_owned(), mtime, size: md.len() as i64 })
        })
        .collect()
}

fn clean(s: Option<std::borrow::Cow<'_, str>>) -> Option<String> {
    s.map(|v| v.trim().trim_matches('\0').to_string()).filter(|v| !v.is_empty())
}

fn file_stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Reads tags and audio properties of one file.
pub fn read_meta(path: &Path) -> Result<TrackMeta, String> {
    let tagged = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    let props = tagged.properties();
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());

    let mut m = TrackMeta {
        path: path.to_string_lossy().into_owned(),
        duration_ms: props.duration().as_millis() as i64,
        codec: codec_name(&tagged),
        ..Default::default()
    };

    if let Some(tag) = tag {
        m.title = clean(tag.title()).unwrap_or_default();
        m.artist = clean(tag.artist()).unwrap_or_default();
        m.album = clean(tag.album()).unwrap_or_default();
        m.album_artist = clean(tag.get_string(ItemKey::AlbumArtist).map(Into::into)).unwrap_or_default();
        m.track_no = tag.track().map(|n| n as i64);
        m.disc_no = tag.disk().map(|n| n as i64);
        m.year = tag.date().map(|d| d.year as i64);
    }

    if m.track_no.is_none() {
        m.track_no = leading_number(&file_stem(path));
    }
    if m.title.is_empty() {
        m.title = file_stem(path);
    }
    if m.artist.is_empty() {
        m.artist = if m.album_artist.is_empty() { "Unknown Artist".into() } else { m.album_artist.clone() };
    }
    if m.album_artist.is_empty() {
        m.album_artist = main_artist(&m.artist);
    }
    if m.album.is_empty() {
        m.album = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Unknown Album".into());
    }
    Ok(m)
}

/// The first of several artists:
/// "A; B" and "A feat. B" -> "A". Names with "&", "," or "/" stay whole.
pub fn main_artist(artist: &str) -> String {
    let lower = artist.to_ascii_lowercase();
    let end = [";", "\0", " feat. ", " feat ", " ft. ", " ft ", " featuring ", " (feat"]
        .iter()
        .filter_map(|s| lower.find(s))
        .filter(|i| *i > 0)
        .min()
        .unwrap_or(artist.len());
    artist[..end].trim().to_string()
}

/// "07 Song" / "07. Song" / "07 - Song" -> Some(7). Used when tags have no track number.
fn leading_number(stem: &str) -> Option<i64> {
    let digits: String = stem.chars().take_while(|c| c.is_ascii_digit()).collect();
    let rest = &stem[digits.len()..];
    let separated = rest.is_empty() || rest.starts_with([' ', '.', '-', '_']);
    if (1..=3).contains(&digits.len()) && separated {
        digits.parse().ok().filter(|n| *n > 0)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{leading_number, main_artist};

    #[test]
    fn main_artist_drops_guests() {
        for (tag, want) in [
            ("Daft Punk; Panda Bear", "Daft Punk"),
            ("Jay FEAT. Kay", "Jay"),
            ("AC/DC", "AC/DC"),
            ("Simon & Garfunkel", "Simon & Garfunkel"),
            ("Daft Crew", "Daft Crew"),
        ] {
            assert_eq!(main_artist(tag), want);
        }
    }

    #[test]
    fn track_number_from_file_name() {
        assert_eq!(leading_number("07 WAV tone"), Some(7));
        assert_eq!(leading_number("12. Song"), Some(12));
        assert_eq!(leading_number("1999 Song"), None);
        assert_eq!(leading_number("2Pac track"), None);
        assert_eq!(leading_number("Song"), None);
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quality {
    pub format: String,
    /// kbit/s
    pub bitrate: Option<u32>,
    /// Hz
    pub sample_rate: Option<u32>,
    /// Lossless formats only.
    pub bit_depth: Option<u8>,
}

/// Format, bitrate and resolution of a file, read from the file itself.
pub fn quality(path: &Path) -> Result<Quality, String> {
    let tagged = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    let p = tagged.properties();
    let format = codec_name(&tagged);
    let lossless = ["FLAC", "ALAC", "WAV", "AIFF"].contains(&format.as_str());
    Ok(Quality {
        bitrate: p.audio_bitrate().or(p.overall_bitrate()).filter(|b| *b > 0),
        sample_rate: p.sample_rate().filter(|r| *r > 0),
        bit_depth: p.bit_depth().filter(|_| lossless),
        format,
    })
}

fn codec_name(tagged: &lofty::file::TaggedFile) -> String {
    use lofty::file::FileType;
    match tagged.file_type() {
        FileType::Mpeg => "MP3",
        FileType::Flac => "FLAC",
        FileType::Mp4 => {
            // M4A container: ALAC is lossless, otherwise assume AAC
            return if tagged.properties().bit_depth().is_some() { "ALAC".into() } else { "AAC".into() };
        }
        FileType::Aac => "AAC",
        FileType::Vorbis => "Vorbis",
        FileType::Opus => "Opus",
        FileType::Wav => "WAV",
        FileType::Aiff => "AIFF",
        other => return format!("{other:?}"),
    }
    .into()
}

/// Scans one folder: adds new and changed files, removes missing ones,
/// then looks up covers for albums that do not have one yet.
pub fn scan_folder(
    conn: &mut Connection,
    folder_id: i64,
    folder_path: &Path,
    covers_dir: &Path,
    mut progress: impl FnMut(usize, usize),
) -> Result<ScanSummary, String> {
    let started = Instant::now();
    let mut summary = ScanSummary::default();
    if !folder_path.is_dir() {
        // An unplugged drive must not wipe its songs from the library.
        log::warn!("folder not available, skipped: {}", folder_path.display());
        return Ok(summary);
    }
    let files = collect_files(folder_path);
    let known = db::folder_index(conn, folder_id).map_err(|e| e.to_string())?;

    let seen: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    let removed: Vec<i64> = known
        .iter()
        .filter(|(p, _)| !seen.contains(p.as_str()))
        .map(|(_, (id, _, _))| *id)
        .collect();

    let changed: Vec<&FileInfo> = files
        .iter()
        .filter(|f| match known.get(&f.path) {
            Some((_, mtime, size)) => *mtime != f.mtime || *size != f.size,
            None => true,
        })
        .collect();
    summary.unchanged = files.len() - changed.len();

    let total = changed.len();
    progress(0, total);
    let mut done = 0;
    for chunk in changed.chunks(BATCH) {
        let metas: Vec<Result<TrackMeta, String>> = chunk
            .par_iter()
            .map(|f| {
                read_meta(Path::new(&f.path)).map(|mut m| {
                    m.mtime = f.mtime;
                    m.size = f.size;
                    m
                })
            })
            .collect();

        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for m in metas {
            match m {
                Ok(m) => {
                    db::upsert_track(&tx, folder_id, &m).map_err(|e| e.to_string())?;
                    summary.added_or_updated += 1;
                }
                Err(e) => {
                    log::warn!("skipping unreadable file: {e}");
                    summary.failed += 1;
                }
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        done += chunk.len();
        progress(done, total);
    }

    {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        db::delete_tracks(&tx, &removed).map_err(|e| e.to_string())?;
        db::prune_orphans(&tx).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    summary.removed = removed.len();

    // Covers for new albums, read in parallel and written in one transaction.
    let need = db::albums_needing_cover(conn).map_err(|e| e.to_string())?;
    let found: Vec<(i64, Option<String>)> = need
        .par_iter()
        .map(|(album_id, paths)| (*album_id, covers::find_cover(paths, covers_dir)))
        .collect();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    for (id, cover) in &found {
        db::set_cover(&tx, *id, cover.as_deref()).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;

    summary.elapsed_ms = started.elapsed().as_millis();
    Ok(summary)
}
