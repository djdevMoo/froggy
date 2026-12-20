use super::models::*;
use crate::lastfm::Play;
use crate::player::effects::EffectsState;
use rusqlite::functions::FunctionFlags;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};
use std::path::Path;

pub type DbResult<T> = rusqlite::Result<T>;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS folders (
    id   INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE COLLATE NOCASE
);
CREATE TABLE IF NOT EXISTS artists (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);
CREATE TABLE IF NOT EXISTS albums (
    id              INTEGER PRIMARY KEY,
    title           TEXT NOT NULL COLLATE NOCASE,
    album_artist_id INTEGER NOT NULL REFERENCES artists(id),
    year            INTEGER,
    cover_path      TEXT,
    cover_checked   INTEGER NOT NULL DEFAULT 0,
    UNIQUE (title, album_artist_id)
);
CREATE TABLE IF NOT EXISTS tracks (
    id          INTEGER PRIMARY KEY,
    folder_id   INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    path        TEXT NOT NULL UNIQUE,
    title       TEXT NOT NULL,
    artist_id   INTEGER NOT NULL REFERENCES artists(id),
    album_id    INTEGER NOT NULL REFERENCES albums(id),
    track_no    INTEGER,
    disc_no     INTEGER,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    codec       TEXT NOT NULL DEFAULT '',
    mtime       INTEGER NOT NULL,
    size        INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
-- Keyed by path so they survive a folder being removed and added again.
CREATE TABLE IF NOT EXISTS track_effects (
    path    TEXT PRIMARY KEY,
    effects TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS scrobbles (
    id   INTEGER PRIMARY KEY,
    play TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS tracks_album  ON tracks(album_id);
CREATE INDEX IF NOT EXISTS tracks_artist ON tracks(artist_id);
CREATE INDEX IF NOT EXISTS tracks_folder ON tracks(folder_id);
CREATE INDEX IF NOT EXISTS albums_artist ON albums(album_artist_id);
"#;

pub fn open(path: &Path) -> DbResult<Connection> {
    let conn = Connection::open(path)?;
    init(&conn)?;
    Ok(conn)
}

pub fn init(conn: &Connection) -> DbResult<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;",
    )?;
    // SQLite's own lower() only handles ASCII.
    conn.create_scalar_function("fold", 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |c| {
        Ok(c.get::<String>(0)?.to_lowercase())
    })?;
    conn.execute_batch(SCHEMA)
}

// ---------- settings ----------

/// A setting stored as JSON; None if missing or no longer readable.
pub fn get_setting<T: DeserializeOwned>(conn: &Connection, key: &str) -> Option<T> {
    let text: String = conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn set_setting<T: Serialize>(conn: &Connection, key: &str, value: &T) -> DbResult<()> {
    let text = serde_json::to_string(value).expect("settings serialise");
    conn.execute("INSERT OR REPLACE INTO settings(key, value) VALUES (?1, ?2)", [key, &text])?;
    Ok(())
}

pub fn track_effects(conn: &Connection, path: &str) -> Option<EffectsState> {
    let text: String =
        conn.query_row("SELECT effects FROM track_effects WHERE path = ?1", [path], |r| r.get(0)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn set_track_effects(conn: &Connection, path: &str, effects: Option<&EffectsState>) -> DbResult<()> {
    match effects {
        Some(e) => {
            let text = serde_json::to_string(e).expect("effects serialise");
            conn.execute("INSERT OR REPLACE INTO track_effects(path, effects) VALUES (?1, ?2)", [path, &text])?
        }
        None => conn.execute("DELETE FROM track_effects WHERE path = ?1", [path])?,
    };
    Ok(())
}

pub fn queue_scrobble(conn: &Connection, play: &Play) -> DbResult<()> {
    conn.execute("INSERT INTO scrobbles(play) VALUES (?1)", [serde_json::to_string(play).expect("play serialises")])?;
    Ok(())
}

pub fn pending_scrobbles(conn: &Connection) -> DbResult<Vec<(i64, Play)>> {
    let mut st = conn.prepare("SELECT id, play FROM scrobbles ORDER BY id")?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
    Ok(rows.flatten().filter_map(|(id, p)| Some((id, serde_json::from_str(&p).ok()?))).collect())
}

pub fn remove_scrobble(conn: &Connection, id: i64) -> DbResult<()> {
    conn.execute("DELETE FROM scrobbles WHERE id = ?1", [id])?;
    Ok(())
}

// ---------- folders ----------

pub fn add_folder(conn: &Connection, path: &str) -> DbResult<i64> {
    conn.execute("INSERT OR IGNORE INTO folders(path) VALUES (?1)", [path])?;
    conn.query_row("SELECT id FROM folders WHERE path = ?1", [path], |r| r.get(0))
}

pub fn remove_folder(conn: &Connection, id: i64) -> DbResult<()> {
    conn.execute("DELETE FROM tracks WHERE folder_id = ?1", [id])?;
    conn.execute("DELETE FROM folders WHERE id = ?1", [id])?;
    prune_orphans(conn)
}

pub fn list_folders(conn: &Connection) -> DbResult<Vec<Folder>> {
    let mut st = conn.prepare("SELECT id, path FROM folders ORDER BY path")?;
    let rows = st.query_map([], |r| Ok(Folder { id: r.get(0)?, path: r.get(1)? }))?;
    rows.collect()
}

// ---------- scanner support ----------

/// path -> (id, mtime, size) for every track under a folder.
pub fn folder_index(conn: &Connection, folder_id: i64) -> DbResult<std::collections::HashMap<String, (i64, i64, i64)>> {
    let mut st = conn.prepare("SELECT path, id, mtime, size FROM tracks WHERE folder_id = ?1")?;
    let rows = st.query_map([folder_id], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?;
    rows.collect()
}

fn artist_id(conn: &Connection, name: &str) -> DbResult<i64> {
    conn.execute("INSERT OR IGNORE INTO artists(name) VALUES (?1)", [name])?;
    conn.query_row("SELECT id FROM artists WHERE name = ?1", [name], |r| r.get(0))
}

fn album_id(conn: &Connection, title: &str, artist_id: i64, year: Option<i64>) -> DbResult<i64> {
    conn.execute(
        "INSERT OR IGNORE INTO albums(title, album_artist_id, year) VALUES (?1, ?2, ?3)",
        params![title, artist_id, year],
    )?;
    let (id, existing_year): (i64, Option<i64>) = conn.query_row(
        "SELECT id, year FROM albums WHERE title = ?1 AND album_artist_id = ?2",
        params![title, artist_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if existing_year.is_none() && year.is_some() {
        conn.execute("UPDATE albums SET year = ?1 WHERE id = ?2", params![year, id])?;
    }
    Ok(id)
}

/// Inserts or updates one track (call inside a transaction for speed).
pub fn upsert_track(conn: &Connection, folder_id: i64, m: &TrackMeta) -> DbResult<i64> {
    let artist = artist_id(conn, &m.artist)?;
    let album_artist = if m.album_artist.eq_ignore_ascii_case(&m.artist) { artist } else { artist_id(conn, &m.album_artist)? };
    let album = album_id(conn, &m.album, album_artist, m.year)?;
    conn.execute(
        "INSERT INTO tracks(folder_id, path, title, artist_id, album_id, track_no, disc_no, duration_ms, codec, mtime, size)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(path) DO UPDATE SET
           folder_id = excluded.folder_id, title = excluded.title, artist_id = excluded.artist_id,
           album_id = excluded.album_id, track_no = excluded.track_no, disc_no = excluded.disc_no,
           duration_ms = excluded.duration_ms, codec = excluded.codec, mtime = excluded.mtime, size = excluded.size",
        params![folder_id, m.path, m.title, artist, album, m.track_no, m.disc_no, m.duration_ms, m.codec, m.mtime, m.size],
    )?;
    conn.query_row("SELECT id FROM tracks WHERE path = ?1", [&m.path], |r| r.get(0))
}

pub fn delete_tracks(conn: &Connection, ids: &[i64]) -> DbResult<()> {
    let mut st = conn.prepare("DELETE FROM tracks WHERE id = ?1")?;
    for id in ids {
        st.execute([id])?;
    }
    Ok(())
}

pub fn prune_orphans(conn: &Connection) -> DbResult<()> {
    conn.execute_batch(
        "DELETE FROM albums WHERE id NOT IN (SELECT DISTINCT album_id FROM tracks);
         DELETE FROM artists WHERE id NOT IN (SELECT DISTINCT artist_id FROM tracks)
                               AND id NOT IN (SELECT DISTINCT album_artist_id FROM albums);",
    )
}

/// Albums without a cover (it may have been added since), with up to 6 of their track
/// paths in album order (not every file carries embedded art).
pub fn albums_needing_cover(conn: &Connection) -> DbResult<Vec<(i64, Vec<String>)>> {
    let ids: Vec<i64> = {
        let mut st = conn.prepare("SELECT id FROM albums WHERE cover_path IS NULL")?;
        let rows = st.query_map([], |r| r.get(0))?;
        rows.collect::<DbResult<_>>()?
    };
    let mut st = conn.prepare(&format!("SELECT t.path FROM tracks t WHERE t.album_id = ?1 ORDER BY {TRACK_ORDER} LIMIT 6"))?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let paths: Vec<String> = st.query_map([id], |r| r.get(0))?.collect::<DbResult<_>>()?;
        if !paths.is_empty() {
            out.push((id, paths));
        }
    }
    Ok(out)
}

/// Album order: disc, then track number (untagged last), then file name.
const TRACK_ORDER: &str = "COALESCE(t.disc_no, 1), COALESCE(t.track_no, 1000000), t.path";

pub fn set_cover(conn: &Connection, album_id: i64, cover: Option<&str>) -> DbResult<()> {
    conn.execute(
        "UPDATE albums SET cover_path = ?1, cover_checked = 1 WHERE id = ?2",
        params![cover, album_id],
    )?;
    Ok(())
}

// ---------- queries for the UI ----------

pub fn list_albums(conn: &Connection, artist_id: Option<i64>) -> DbResult<Vec<Album>> {
    let mut st = conn.prepare(
        "SELECT a.id, a.title, ar.name, ar.id, a.year, a.cover_path,
                COUNT(t.id), COALESCE(SUM(t.duration_ms), 0)
         FROM albums a
         JOIN artists ar ON ar.id = a.album_artist_id
         JOIN tracks t ON t.album_id = a.id
         WHERE (?1 IS NULL OR a.album_artist_id = ?1 OR t.artist_id = ?1)
         GROUP BY a.id
         ORDER BY ar.name COLLATE NOCASE, a.year, a.title COLLATE NOCASE",
    )?;
    let rows = st.query_map([artist_id], |r| {
        Ok(Album {
            id: r.get(0)?,
            title: r.get(1)?,
            artist: r.get(2)?,
            artist_id: r.get(3)?,
            year: r.get(4)?,
            cover_path: r.get(5)?,
            track_count: r.get(6)?,
            duration_ms: r.get(7)?,
        })
    })?;
    rows.collect()
}

pub fn get_album(conn: &Connection, id: i64) -> DbResult<Option<Album>> {
    Ok(list_albums(conn, None)?.into_iter().find(|a| a.id == id))
}

/// Album artists only: guests on single tracks do not get their own entry.
pub fn list_artists(conn: &Connection) -> DbResult<Vec<Artist>> {
    let mut st = conn.prepare(
        "SELECT ar.id, ar.name,
                (SELECT COUNT(*) FROM albums a WHERE a.album_artist_id = ar.id),
                (SELECT COUNT(*) FROM tracks t JOIN albums a ON a.id = t.album_id WHERE a.album_artist_id = ar.id),
                (SELECT a.cover_path FROM albums a WHERE a.album_artist_id = ar.id AND a.cover_path IS NOT NULL LIMIT 1)
         FROM artists ar
         WHERE EXISTS (SELECT 1 FROM albums a WHERE a.album_artist_id = ar.id)
         ORDER BY ar.name COLLATE NOCASE",
    )?;
    let rows = st.query_map([], |r| {
        Ok(Artist { id: r.get(0)?, name: r.get(1)?, album_count: r.get(2)?, track_count: r.get(3)?, cover_path: r.get(4)? })
    })?;
    rows.collect()
}

const TRACK_SELECT: &str = "SELECT t.id, t.path, t.title, ar.name, al.title, al.id, t.track_no, t.disc_no,
       t.duration_ms, t.codec, al.cover_path
FROM tracks t
JOIN artists ar ON ar.id = t.artist_id
JOIN albums al ON al.id = t.album_id";

fn map_track(r: &rusqlite::Row) -> DbResult<Track> {
    Ok(Track {
        id: r.get(0)?,
        path: r.get(1)?,
        title: r.get(2)?,
        artist: r.get(3)?,
        album: r.get(4)?,
        album_id: r.get(5)?,
        track_no: r.get(6)?,
        disc_no: r.get(7)?,
        duration_ms: r.get(8)?,
        codec: r.get(9)?,
        cover_path: r.get(10)?,
    })
}

pub fn list_tracks(conn: &Connection) -> DbResult<Vec<Track>> {
    let sql = format!("{TRACK_SELECT} ORDER BY ar.name COLLATE NOCASE, al.title COLLATE NOCASE, {TRACK_ORDER}");
    let mut st = conn.prepare(&sql)?;
    let rows = st.query_map([], map_track)?;
    rows.collect()
}

pub fn album_tracks(conn: &Connection, album_id: i64) -> DbResult<Vec<Track>> {
    let sql = format!("{TRACK_SELECT} WHERE t.album_id = ?1 ORDER BY {TRACK_ORDER}");
    let mut st = conn.prepare(&sql)?;
    let rows = st.query_map([album_id], map_track)?;
    rows.collect()
}

pub fn track_by_path(conn: &Connection, path: &str) -> DbResult<Option<Track>> {
    conn.query_row(&format!("{TRACK_SELECT} WHERE t.path = ?1"), [path], map_track).optional()
}

pub fn tracks_by_ids(conn: &Connection, ids: &[i64]) -> DbResult<Vec<Track>> {
    let sql = format!("{TRACK_SELECT} WHERE t.id = ?1");
    let mut st = conn.prepare(&sql)?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(t) = st.query_row([id], map_track).optional()? {
            out.push(t);
        }
    }
    Ok(out)
}

#[derive(Debug, Serialize)]
pub struct SearchResults {
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub tracks: Vec<Track>,
}

/// Every word must appear somewhere in the title, artist or album.
pub fn search(conn: &Connection, query: &str) -> DbResult<SearchResults> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    if words.is_empty() {
        return Ok(SearchResults { artists: vec![], albums: vec![], tracks: vec![] });
    }
    let hit = |text: String| {
        let text = text.to_lowercase();
        words.iter().all(|w| text.contains(w.as_str()))
    };
    let filter = vec!["instr(fold(t.title || ' ' || ar.name || ' ' || al.title), ?) > 0"; words.len()].join(" AND ");
    let sql = format!(
        "{TRACK_SELECT} WHERE {filter} ORDER BY instr(fold(t.title), ?) = 0, t.title COLLATE NOCASE LIMIT 300"
    );
    let mut st = conn.prepare(&sql)?;
    let args = rusqlite::params_from_iter(words.iter().chain(words.first()));
    let tracks = st.query_map(args, map_track)?.collect::<DbResult<_>>()?;
    Ok(SearchResults {
        artists: list_artists(conn)?.into_iter().filter(|a| hit(a.name.clone())).take(12).collect(),
        albums: list_albums(conn, None)?.into_iter().filter(|a| hit(format!("{} {}", a.title, a.artist))).take(24).collect(),
        tracks,
    })
}

pub fn counts(conn: &Connection) -> DbResult<(i64, i64, i64)> {
    conn.query_row(
        "SELECT (SELECT COUNT(*) FROM tracks), (SELECT COUNT(*) FROM albums), (SELECT COUNT(*) FROM artists)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(path: &str, title: &str, artist: &str, album: &str, n: i64) -> TrackMeta {
        TrackMeta {
            path: path.into(),
            title: title.into(),
            artist: artist.into(),
            album_artist: artist.into(),
            album: album.into(),
            track_no: Some(n),
            duration_ms: 1000,
            codec: "FLAC".into(),
            mtime: 1,
            size: 10,
            ..Default::default()
        }
    }

    #[test]
    fn artists_are_album_artists() {
        let c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        let f = add_folder(&c, r"C:\Music").unwrap();
        for (i, artist) in ["Daft Punk", "Daft Punk; Panda Bear", "Daft Punk; Todd Edwards"].iter().enumerate() {
            let mut m = meta(&i.to_string(), "T", artist, "RAM", i as i64 + 1);
            m.album_artist = "Daft Punk".into();
            upsert_track(&c, f, &m).unwrap();
        }
        let a = list_artists(&c).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].name.as_str(), a[0].album_count, a[0].track_count), ("Daft Punk", 1, 3));
        assert_eq!(search(&c, "daft").unwrap().artists.len(), 1);
    }

    #[test]
    fn search_matches_words_across_fields() {
        let c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        let f = add_folder(&c, r"C:\Music").unwrap();
        upsert_track(&c, f, &meta("1", "Jóga", "BJÖRK", "Homogenic", 1)).unwrap();
        upsert_track(&c, f, &meta("2", "100% Pure", "Crystal", "Homogenic Mix", 1)).unwrap();
        let r = search(&c, "björk homo").unwrap();
        assert_eq!((r.tracks.len(), r.albums.len(), r.artists.len()), (1, 1, 0));
        assert_eq!(r.tracks[0].title, "Jóga");
        assert_eq!(search(&c, "%").unwrap().tracks.len(), 1, "no wildcards");
        assert_eq!(search(&c, "  ").unwrap().tracks.len(), 0);
    }

    #[test]
    fn upsert_groups_albums_and_prunes() {
        let c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        let f = add_folder(&c, r"C:\Music").unwrap();
        upsert_track(&c, f, &meta(r"C:\Music\a\1.flac", "One", "Band", "First", 1)).unwrap();
        upsert_track(&c, f, &meta(r"C:\Music\a\2.flac", "Two", "Band", "First", 2)).unwrap();
        let id3 = upsert_track(&c, f, &meta(r"C:\Music\b\1.flac", "Solo", "Other", "Second", 1)).unwrap();

        let albums = list_albums(&c, None).unwrap();
        assert_eq!(albums.len(), 2);
        assert_eq!(albums[0].title, "First");
        assert_eq!(albums[0].track_count, 2);

        // re-upsert same path updates in place
        upsert_track(&c, f, &meta(r"C:\Music\a\1.flac", "One (edit)", "Band", "First", 1)).unwrap();
        assert_eq!(counts(&c).unwrap().0, 3);
        let t = album_tracks(&c, albums[0].id).unwrap();
        assert_eq!(t[0].title, "One (edit)");

        delete_tracks(&c, &[id3]).unwrap();
        prune_orphans(&c).unwrap();
        assert_eq!(counts(&c).unwrap(), (2, 1, 1));

        remove_folder(&c, f).unwrap();
        assert_eq!(counts(&c).unwrap(), (0, 0, 0));
    }
}
