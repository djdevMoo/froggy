//! One-time steps that carry data over from earlier versions.

use crate::library::{db, lyrics};
use rusqlite::Connection;
use std::path::Path;

/// Folder name used before the app was called Froggy.
pub const OLD_IDENTIFIER: &str = "dev.local.musicplayer";

/// Copies library, settings, covers and rooms from the old app folders. The
/// originals stay untouched. Does nothing if there is already a library.
pub fn import(old_data: &Path, old_cache: &Path, data: &Path, cache: &Path) -> Result<bool, String> {
    let (from, to) = (old_data.join("library.db"), data.join("library.db"));
    if to.exists() || !from.exists() {
        return Ok(false);
    }
    let text = |e: &dyn std::fmt::Display| e.to_string();
    copy_files(&old_cache.join("covers"), &cache.join("covers"));
    copy_files(&old_data.join("rooms"), &data.join("rooms"));

    // Built under a temporary name, so an interrupted import starts over.
    let part = data.join("library.importing");
    let _ = std::fs::remove_file(&part);
    let old = Connection::open(&from).map_err(|e| text(&e))?;
    old.execute("VACUUM INTO ?1", [part.to_string_lossy()]).map_err(|e| text(&e))?;
    drop(old);
    let new = Connection::open(&part).map_err(|e| text(&e))?;
    new.execute(
        "UPDATE albums SET cover_path = replace(cover_path, ?1, ?2)",
        [old_cache.to_string_lossy(), cache.to_string_lossy()],
    )
    .map_err(|e| text(&e))?;
    new.close().map_err(|(_, e)| text(&e))?;
    std::fs::rename(&part, &to).map_err(|e| text(&e))?;
    Ok(true)
}

fn copy_files(from: &Path, to: &Path) {
    let _ = std::fs::create_dir_all(to);
    for e in std::fs::read_dir(from).into_iter().flatten().flatten() {
        if e.path().is_file() {
            if let Err(err) = std::fs::copy(e.path(), to.join(e.file_name())) {
                log::warn!("import: {}: {err}", e.path().display());
            }
        }
    }
}

/// Downloaded lyrics used to live inside the database; they are files now.
pub fn lyrics_to_files(conn: &Connection, dir: &Path) -> rusqlite::Result<()> {
    let exists: bool =
        conn.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'lyrics_cache')", [], |r| r.get(0))?;
    if !exists {
        return Ok(());
    }
    let rows: Vec<(String, String)> = conn
        .prepare("SELECT path, text FROM lyrics_cache")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (path, words) in rows {
        if let Some(t) = db::track_by_path(conn, &path)? {
            if let Err(e) = lyrics::save(dir, &t, &words) {
                log::warn!("lyrics for {path} not moved: {e}");
            }
        }
    }
    conn.execute_batch("DROP TABLE lyrics_cache")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::models::TrackMeta;

    #[test]
    fn brings_the_old_library_along() {
        let t = tempfile::tempdir().unwrap();
        let dir = |n: &str| {
            let d = t.path().join(n);
            std::fs::create_dir_all(&d).unwrap();
            d
        };
        let (od, oc, nd, nc) = (dir("old's"), dir("old cache"), dir("new"), dir("new cache"));
        std::fs::create_dir_all(oc.join("covers")).unwrap();
        std::fs::write(oc.join("covers").join("a.jpg"), "img").unwrap();

        let conn = db::open(&od.join("library.db")).unwrap();
        let f = db::add_folder(&conn, r"C:\Music").unwrap();
        let meta = TrackMeta {
            path: r"C:\Music\1.flac".into(), title: "One: more?".into(), artist: "A".into(),
            album_artist: "A".into(), album: "B".into(), ..Default::default()
        };
        db::upsert_track(&conn, f, &meta).unwrap();
        let album = db::list_albums(&conn, None).unwrap()[0].id;
        db::set_cover(&conn, album, Some(&oc.join("covers").join("a.jpg").to_string_lossy())).unwrap();
        db::set_setting(&conn, "lyricsOnline", &true).unwrap();
        conn.execute_batch("CREATE TABLE lyrics_cache (path TEXT, text TEXT); INSERT INTO lyrics_cache VALUES ('C:\\Music\\1.flac', '[00:01.00]Hi')").unwrap();

        // The old app may still be open (conn is alive here).
        assert!(import(&od, &oc, &nd, &nc).unwrap());
        assert!(!import(&od, &oc, &nd, &nc).unwrap(), "only once");
        let new = db::open(&nd.join("library.db")).unwrap();
        let cover = db::list_albums(&new, None).unwrap()[0].cover_path.clone().unwrap();
        assert!(Path::new(&cover).starts_with(&nc) && Path::new(&cover).exists(), "{cover}");
        assert_eq!(db::get_setting(&new, "lyricsOnline"), Some(true));

        let words = nd.join("lyrics");
        lyrics_to_files(&new, &words).unwrap();
        lyrics_to_files(&new, &words).unwrap();
        assert_eq!(std::fs::read_to_string(words.join("A - One_ more_ (B).lrc")).unwrap(), "[00:01.00]Hi");
        assert_eq!(db::counts(&conn).unwrap().0, 1, "old library untouched");
    }
}
