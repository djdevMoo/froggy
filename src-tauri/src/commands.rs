use crate::error::{AppError, AppResult};
use crate::lastfm::{self, Account};
use crate::library::{db, lyrics, models::*, scan};
use crate::player::effects::{EffectsState, Equalizer};
use crate::player::impulses::Room;
use crate::player::{export, Player, PlayerState, Repeat, ReplayGain};
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

fn player(state: &AppState) -> AppResult<&Player> {
    state
        .player
        .as_ref()
        .map_err(|e| AppError::Msg(format!("Audio engine unavailable: {e}")))
}

// ---------- library ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryInfo {
    folders: Vec<Folder>,
    tracks: i64,
    albums: i64,
    artists: i64,
    scanning: bool,
    engine_error: Option<String>,
    mpv_api: Option<String>,
}

#[tauri::command(async)]
pub fn library_info(state: State<AppState>) -> AppResult<LibraryInfo> {
    let conn = state.db.lock();
    let (tracks, albums, artists) = db::counts(&conn)?;
    Ok(LibraryInfo {
        folders: db::list_folders(&conn)?,
        tracks,
        albums,
        artists,
        scanning: state.scanning.load(Ordering::SeqCst),
        engine_error: state.player.as_ref().err().cloned(),
        mpv_api: state.player.as_ref().ok().map(|_| {
            let (a, b) = crate::mpv::client_api_version();
            format!("{a}.{b}")
        }),
    })
}

/// Opens the folder picker, adds the folder and starts a scan.
#[tauri::command]
pub async fn pick_and_add_folder(app: AppHandle, state: State<'_, AppState>) -> AppResult<Option<Folder>> {
    let Some(picked) = app.dialog().file().set_title("Choose a music folder").blocking_pick_folder() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| AppError::Msg(e.to_string()))?;
    let folder = add_folder_path(&app, &state, path)?;
    Ok(Some(folder))
}

/// Adds a folder by path (used by tests and power users).
#[tauri::command(async)]
pub fn add_folder(app: AppHandle, state: State<AppState>, path: String) -> AppResult<Folder> {
    add_folder_path(&app, &state, PathBuf::from(path))
}

fn add_folder_path(app: &AppHandle, state: &AppState, path: PathBuf) -> AppResult<Folder> {
    if !path.is_dir() {
        return Err(AppError::Msg(format!("Not a folder: {}", path.display())));
    }
    let p = path.to_string_lossy().into_owned();
    let id = db::add_folder(&state.db.lock(), &p)?;
    start_scan(app.clone(), state)?;
    Ok(Folder { id, path: p })
}

#[tauri::command(async)]
pub fn remove_folder(app: AppHandle, state: State<AppState>, id: i64) -> AppResult<()> {
    if state.scanning.load(Ordering::SeqCst) {
        return Err(AppError::Msg("Wait for the scan to finish first".into()));
    }
    db::remove_folder(&state.db.lock(), id)?;
    let _ = app.emit("library://changed", ());
    Ok(())
}

#[tauri::command(async)]
pub fn rescan(app: AppHandle, state: State<AppState>) -> AppResult<()> {
    start_scan(app, &state)
}

/// Scans every folder on a background thread with its own DB connection.
fn start_scan(app: AppHandle, state: &AppState) -> AppResult<()> {
    if state.scanning.swap(true, Ordering::SeqCst) {
        // A scan is already running; flag it to run once more when done.
        state.rescan_pending.store(true, Ordering::SeqCst);
        return Ok(());
    }
    let db_path = state.db_path.clone();
    let covers_dir = state.covers_dir.clone();
    let scanning = state.scanning.clone();
    let pending = state.rescan_pending.clone();
    std::thread::Builder::new()
        .name("library-scan".into())
        .spawn(move || {
            loop {
                pending.store(false, Ordering::SeqCst);
                let mut total = ScanSummary::default();
                let result = (|| -> Result<(), String> {
                    let mut conn = db::open(&db_path).map_err(|e| e.to_string())?;
                    let folders = db::list_folders(&conn).map_err(|e| e.to_string())?;
                    for f in folders {
                        let folder_name = f.path.clone();
                        let app2 = app.clone();
                        let s = scan::scan_folder(&mut conn, f.id, std::path::Path::new(&f.path), &covers_dir, |done, t| {
                            let _ = app2.emit("library://scan-progress", ScanProgress { done, total: t, folder: folder_name.clone() });
                        })?;
                        total.added_or_updated += s.added_or_updated;
                        total.removed += s.removed;
                        total.unchanged += s.unchanged;
                        total.failed += s.failed;
                        total.elapsed_ms += s.elapsed_ms;
                    }
                    Ok(())
                })();
                if let Err(e) = result {
                    let _ = app.emit("library://scan-error", e);
                }
                let _ = app.emit("library://scan-done", total);
                if !pending.load(Ordering::SeqCst) {
                    break;
                }
            }
            scanning.store(false, Ordering::SeqCst);
        })
        .map_err(|e| AppError::Msg(e.to_string()))?;
    Ok(())
}

#[tauri::command(async)]
pub fn list_albums(state: State<AppState>, artist_id: Option<i64>) -> AppResult<Vec<Album>> {
    Ok(db::list_albums(&state.db.lock(), artist_id)?)
}

#[tauri::command(async)]
pub fn get_album(state: State<AppState>, id: i64) -> AppResult<Option<Album>> {
    Ok(db::get_album(&state.db.lock(), id)?)
}

#[tauri::command(async)]
pub fn list_artists(state: State<AppState>) -> AppResult<Vec<Artist>> {
    Ok(db::list_artists(&state.db.lock())?)
}

#[tauri::command(async)]
pub fn list_tracks(state: State<AppState>) -> AppResult<Vec<Track>> {
    Ok(db::list_tracks(&state.db.lock())?)
}

#[tauri::command(async)]
pub fn search(state: State<AppState>, query: String) -> AppResult<db::SearchResults> {
    Ok(db::search(&state.db.lock(), &query)?)
}

#[tauri::command(async)]
pub fn album_tracks(state: State<AppState>, album_id: i64) -> AppResult<Vec<Track>> {
    Ok(db::album_tracks(&state.db.lock(), album_id)?)
}

// ---------- playback ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueInfo {
    tracks: Vec<Track>,
    /// Per track: queued by hand.
    queued: Vec<bool>,
    state: PlayerState,
}

fn queue_info(p: &Player) -> QueueInfo {
    QueueInfo { tracks: p.queue(), queued: p.queued(), state: p.state() }
}

#[tauri::command(async)]
pub fn play_tracks(state: State<AppState>, track_ids: Vec<i64>, start_index: usize) -> AppResult<QueueInfo> {
    let tracks = db::tracks_by_ids(&state.db.lock(), &track_ids)?;
    let p = player(&state)?;
    p.play_tracks(tracks, start_index)?;
    Ok(queue_info(p))
}

#[tauri::command(async)]
pub fn enqueue(state: State<AppState>, track_ids: Vec<i64>, first: bool) -> AppResult<QueueInfo> {
    let tracks = db::tracks_by_ids(&state.db.lock(), &track_ids)?;
    let p = player(&state)?;
    p.enqueue(tracks, first)?;
    Ok(queue_info(p))
}

#[tauri::command(async)]
pub fn move_in_queue(state: State<AppState>, from: usize, to: usize) -> AppResult<QueueInfo> {
    let p = player(&state)?;
    p.move_in_queue(from, to)?;
    Ok(queue_info(p))
}

#[tauri::command(async)]
pub fn set_shuffle(state: State<AppState>, on: bool) -> AppResult<QueueInfo> {
    let p = player(&state)?;
    p.set_shuffle(on)?;
    Ok(queue_info(p))
}

#[tauri::command(async)]
pub fn set_repeat(state: State<AppState>, repeat: Repeat) -> AppResult<()> {
    Ok(player(&state)?.set_repeat(repeat)?)
}

#[tauri::command(async)]
pub fn remove_from_queue(state: State<AppState>, index: usize) -> AppResult<QueueInfo> {
    let p = player(&state)?;
    p.remove_from_queue(index)?;
    Ok(queue_info(p))
}

#[tauri::command(async)]
pub fn clear_queue(state: State<AppState>) -> AppResult<QueueInfo> {
    let p = player(&state)?;
    p.clear_queue()?;
    Ok(queue_info(p))
}

#[tauri::command(async)]
pub fn get_queue(state: State<AppState>) -> AppResult<QueueInfo> {
    Ok(queue_info(player(&state)?))
}

#[tauri::command(async)]
pub fn play_index(state: State<AppState>, index: usize) -> AppResult<()> {
    Ok(player(&state)?.play_index(index)?)
}

#[tauri::command(async)]
pub fn toggle_pause(state: State<AppState>) -> AppResult<()> {
    Ok(player(&state)?.toggle_pause()?)
}

#[tauri::command(async)]
pub fn next_track(state: State<AppState>) -> AppResult<()> {
    Ok(player(&state)?.next()?)
}

#[tauri::command(async)]
pub fn previous_track(state: State<AppState>) -> AppResult<()> {
    Ok(player(&state)?.previous()?)
}

#[tauri::command(async)]
pub fn seek(state: State<AppState>, seconds: f64) -> AppResult<()> {
    Ok(player(&state)?.seek(seconds)?)
}

#[tauri::command(async)]
pub fn set_volume(state: State<AppState>, volume: f64) -> AppResult<()> {
    Ok(player(&state)?.set_volume(volume)?)
}

#[tauri::command(async)]
pub fn player_state(state: State<AppState>) -> AppResult<PlayerState> {
    Ok(player(&state)?.state())
}

// ---------- effects ----------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct EffectsInfo {
    effects: EffectsState,
    /// The current song has its own saved sound.
    remembered: bool,
}

fn effects_info(state: &AppState, p: &Player) -> EffectsInfo {
    let remembered =
        p.current_track().is_some_and(|t| db::track_effects(&state.db.lock(), &t.path).is_some());
    EffectsInfo { effects: p.effects(), remembered }
}

/// Called for every new track: uses the song's own sound if it has one,
/// otherwise the general one.
pub fn apply_track_effects(app: &AppHandle, track: &Track) {
    let Some(state) = app.try_state::<AppState>() else { return };
    let Ok(p) = player(&state) else { return };
    let wanted = {
        let conn = state.db.lock();
        let general: EffectsState = db::get_setting(&conn, "effects").unwrap_or_default();
        *state.general_before.lock() = general.clone();
        db::track_effects(&conn, &track.path).unwrap_or(general)
    };
    if wanted != p.effects() {
        if let Err(e) = p.set_effects(wanted) {
            log::warn!("effects: {e}");
        }
    }
    let _ = app.emit("player://effects", effects_info(&state, p));
}

#[tauri::command(async)]
pub fn get_effects(state: State<AppState>) -> AppResult<EffectsInfo> {
    Ok(effects_info(&state, player(&state)?))
}

#[tauri::command(async)]
pub fn set_effects(state: State<AppState>, effects: EffectsState) -> AppResult<EffectsInfo> {
    let p = player(&state)?;
    let effects = p.set_effects(effects)?;
    let info = effects_info(&state, p);
    let conn = state.db.lock();
    match p.current_track().filter(|_| info.remembered) {
        Some(t) => db::set_track_effects(&conn, &t.path, Some(&effects))?,
        None => db::set_setting(&conn, "effects", &effects)?,
    }
    Ok(info)
}

/// Live feedback while a slider moves; nothing is saved.
#[tauri::command(async)]
pub fn preview_effects(state: State<AppState>, effects: EffectsState) -> AppResult<()> {
    Ok(player(&state)?.preview_effects(effects)?)
}

/// Gives the current song its own sound, or returns it to the general one.
/// The general sound goes back to what it was before this song was changed.
#[tauri::command(async)]
pub fn remember_effects(state: State<AppState>, on: bool) -> AppResult<EffectsInfo> {
    let p = player(&state)?;
    let t = p.current_track().ok_or_else(|| AppError::Msg("Play a song first".into()))?;
    if on {
        let conn = state.db.lock();
        db::set_track_effects(&conn, &t.path, Some(&p.effects()))?;
        db::set_setting(&conn, "effects", &*state.general_before.lock())?;
    } else {
        let general = {
            let conn = state.db.lock();
            db::set_track_effects(&conn, &t.path, None)?;
            db::get_setting(&conn, "effects").unwrap_or_default()
        };
        p.set_effects(general)?;
    }
    Ok(effects_info(&state, p))
}

#[tauri::command(async)]
pub fn list_rooms(state: State<AppState>) -> AppResult<Vec<Room>> {
    Ok(player(&state)?.rooms().list())
}

#[tauri::command(async)]
pub fn open_rooms_folder(app: AppHandle, state: State<AppState>) -> AppResult<()> {
    let dir = player(&state)?.rooms().user.clone();
    std::fs::create_dir_all(&dir).map_err(|e| AppError::Msg(e.to_string()))?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| AppError::Msg(e.to_string()))
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Preset {
    name: String,
    effects: EffectsState,
}

#[tauri::command(async)]
pub fn list_presets(state: State<AppState>) -> Vec<Preset> {
    db::get_setting(&state.db.lock(), "presets").unwrap_or_default()
}

/// Saves the current sound under a name, replacing one with the same name.
#[tauri::command(async)]
pub fn save_preset(state: State<AppState>, name: String) -> AppResult<Vec<Preset>> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Msg("Give the preset a name".into()));
    }
    let effects = player(&state)?.effects();
    let conn = state.db.lock();
    let mut all: Vec<Preset> = db::get_setting(&conn, "presets").unwrap_or_default();
    match all.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&name)) {
        Some(p) => p.effects = effects,
        None => all.push(Preset { name, effects }),
    }
    db::set_setting(&conn, "presets", &all)?;
    Ok(all)
}

#[tauri::command(async)]
pub fn delete_preset(state: State<AppState>, name: String) -> AppResult<Vec<Preset>> {
    let conn = state.db.lock();
    let mut all: Vec<Preset> = db::get_setting(&conn, "presets").unwrap_or_default();
    all.retain(|p| p.name != name);
    db::set_setting(&conn, "presets", &all)?;
    Ok(all)
}

// ---------- export ----------

/// Renders the current song with its sound to a file. Runs only when the user
/// presses Export and picks a file in the save dialog; nothing else may call
/// this. `dest` skips the dialog in debug builds, for UI tests.
/// Returns false if the user closed the dialog.
#[tauri::command(async)]
pub fn export_current(app: AppHandle, state: State<AppState>, dest: Option<String>) -> AppResult<bool> {
    let p = player(&state)?;
    let track = p.current_track().ok_or_else(|| AppError::Msg("Play a song first".into()))?;
    let effects = p.effects();
    let label = export::label(&effects);
    let dest = match dest.filter(|_| cfg!(debug_assertions)) {
        Some(d) => PathBuf::from(d),
        None => {
            let name = if label.is_empty() { track.title.clone() } else { format!("{} ({label})", track.title) };
            let name: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '_' } else { c }).collect();
            let mut dialog = app
                .dialog()
                .file()
                .set_title("Export song")
                .set_file_name(format!("{name}.flac"))
                .add_filter("FLAC (lossless)", &["flac"])
                .add_filter("MP3 (320 kbps)", &["mp3"]);
            if let Ok(dir) = app.path().audio_dir() {
                dialog = dialog.set_directory(dir);
            }
            match dialog.blocking_save_file() {
                Some(f) => f.into_path().map_err(|e| AppError::Msg(e.to_string()))?,
                None => return Ok(false),
            }
        }
    };
    if state.exporting.swap(true, Ordering::SeqCst) {
        return Err(AppError::Msg("An export is already running".into()));
    }
    state.export_cancel.store(false, Ordering::SeqCst);
    let job = export::Job { source: track.path.into(), dest, effects, eq: p.equalizer(), label };
    let (rooms, running, cancel) = (p.rooms().clone(), state.exporting.clone(), state.export_cancel.clone());
    std::thread::spawn(move || {
        let mut last = -1.0;
        let result = export::run(&job, &rooms, &cancel, |f| {
            if f - last >= 0.01 {
                last = f;
                let _ = app.emit("export://progress", f);
            }
        });
        running.store(false, Ordering::SeqCst);
        let (path, error) = match result {
            Ok(export::Outcome::Done) => (Some(job.dest.to_string_lossy().into_owned()), None),
            Ok(export::Outcome::Cancelled) => (None, None),
            Err(e) => (None, Some(e)),
        };
        let _ = app.emit("export://done", serde_json::json!({ "path": path, "error": error }));
    });
    Ok(true)
}

#[tauri::command(async)]
pub fn cancel_export(state: State<AppState>) {
    state.export_cancel.store(true, Ordering::SeqCst);
}

#[tauri::command(async)]
pub fn show_in_folder(app: AppHandle, path: String) -> AppResult<()> {
    app.opener().reveal_item_in_dir(path).map_err(|e| AppError::Msg(e.to_string()))
}

// ---------- lyrics ----------

#[tauri::command(async)]
pub fn get_lyrics(state: State<AppState>, track_id: i64) -> AppResult<Option<lyrics::Lyrics>> {
    let (track, online) = {
        let conn = state.db.lock();
        let t = db::tracks_by_ids(&conn, &[track_id])?.pop();
        (t, db::get_setting(&conn, "lyricsOnline").unwrap_or(false))
    };
    let Some(track) = track else { return Ok(None) };
    if let Some((text, source)) = lyrics::local(std::path::Path::new(&track.path)) {
        return Ok(Some(lyrics::parse(&text, source)));
    }
    if let Some(text) = lyrics::saved(&state.lyrics_dir, &track) {
        return Ok(Some(lyrics::parse(&text, "LRCLIB")));
    }
    if !online {
        return Ok(None);
    }
    let Some(text) = lyrics::online("https://lrclib.net", &track)? else { return Ok(None) };
    if let Err(e) = lyrics::save(&state.lyrics_dir, &track, &text) {
        log::warn!("lyrics not saved: {e}");
    }
    Ok(Some(lyrics::parse(&text, "LRCLIB")))
}

/// Opens the folder that holds downloaded lyrics.
#[tauri::command(async)]
pub fn open_lyrics_folder(app: AppHandle, state: State<AppState>) -> AppResult<()> {
    std::fs::create_dir_all(&state.lyrics_dir).map_err(|e| AppError::Msg(e.to_string()))?;
    app.opener()
        .open_path(state.lyrics_dir.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::Msg(e.to_string()))
}

#[tauri::command(async)]
pub fn track_quality(state: State<AppState>, track_id: i64) -> AppResult<Option<scan::Quality>> {
    let track = db::tracks_by_ids(&state.db.lock(), &[track_id])?.pop();
    Ok(track.map(|t| scan::quality(std::path::Path::new(&t.path))).transpose()?)
}

// ---------- settings ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    replaygain: ReplayGain,
    equalizer: Equalizer,
    lyrics_online: bool,
    lastfm: LastfmInfo,
}

/// What the UI may know about the account; the secret stays in the backend.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastfmInfo {
    api_key: String,
    has_secret: bool,
    username: String,
    waiting: bool,
    enabled: bool,
}

#[tauri::command(async)]
pub fn get_settings(state: State<AppState>) -> Settings {
    let conn = state.db.lock();
    let acc: Account = db::get_setting(&conn, "lastfm").unwrap_or_default();
    Settings {
        replaygain: db::get_setting(&conn, "replaygain").unwrap_or_default(),
        equalizer: db::get_setting(&conn, "equalizer").unwrap_or_default(),
        lyrics_online: db::get_setting(&conn, "lyricsOnline").unwrap_or(false),
        lastfm: LastfmInfo {
            has_secret: !acc.secret.is_empty(),
            waiting: !acc.token.is_empty(),
            api_key: acc.api_key,
            username: acc.username,
            enabled: acc.enabled,
        },
    }
}

#[tauri::command(async)]
pub fn set_replaygain(state: State<AppState>, mode: ReplayGain) -> AppResult<()> {
    player(&state)?.set_replaygain(mode)?;
    Ok(db::set_setting(&state.db.lock(), "replaygain", &mode)?)
}

#[tauri::command(async)]
pub fn set_equalizer(state: State<AppState>, equalizer: Equalizer) -> AppResult<Equalizer> {
    let eq = player(&state)?.set_equalizer(equalizer)?;
    db::set_setting(&state.db.lock(), "equalizer", &eq)?;
    Ok(eq)
}

#[tauri::command(async)]
pub fn set_lyrics_online(state: State<AppState>, on: bool) -> AppResult<()> {
    Ok(db::set_setting(&state.db.lock(), "lyricsOnline", &on)?)
}

/// Opens Last.fm in the browser so the user can approve the app. An empty
/// secret keeps the saved one.
#[tauri::command(async)]
pub fn lastfm_connect(app: AppHandle, state: State<AppState>, api_key: String, secret: String) -> AppResult<()> {
    let mut acc: Account = db::get_setting(&state.db.lock(), "lastfm").unwrap_or_default();
    acc.api_key = api_key.trim().into();
    if !secret.trim().is_empty() {
        acc.secret = secret.trim().into();
    }
    if acc.api_key.is_empty() || acc.secret.is_empty() {
        return Err(AppError::Msg("Enter both the API key and the shared secret".into()));
    }
    let (token, url) = lastfm::begin(lastfm::API, &acc).map_err(|e| AppError::Msg(e.message()))?;
    acc.token = token;
    db::set_setting(&state.db.lock(), "lastfm", &acc)?;
    app.opener().open_url(url, None::<&str>).map_err(|e| AppError::Msg(e.to_string()))
}

#[tauri::command(async)]
pub fn lastfm_finish(state: State<AppState>) -> AppResult<()> {
    let mut acc: Account = db::get_setting(&state.db.lock(), "lastfm").unwrap_or_default();
    (acc.session_key, acc.username) = lastfm::finish(lastfm::API, &acc).map_err(|e| AppError::Msg(e.message()))?;
    acc.token.clear();
    acc.enabled = true;
    db::set_setting(&state.db.lock(), "lastfm", &acc)?;
    let _ = state.scrobbler.lock().send(lastfm::Msg::Wake);
    Ok(())
}

#[tauri::command(async)]
pub fn lastfm_enable(state: State<AppState>, on: bool) -> AppResult<()> {
    let conn = state.db.lock();
    let mut acc: Account = db::get_setting(&conn, "lastfm").unwrap_or_default();
    acc.enabled = on;
    db::set_setting(&conn, "lastfm", &acc)?;
    let _ = state.scrobbler.lock().send(lastfm::Msg::Wake);
    Ok(())
}

/// Forgets the account, including the key and secret.
#[tauri::command(async)]
pub fn lastfm_disconnect(state: State<AppState>) -> AppResult<()> {
    Ok(db::set_setting(&state.db.lock(), "lastfm", &Account::default())?)
}
