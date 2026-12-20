pub mod commands;
pub mod error;
pub mod lastfm;
pub mod library;
pub mod migrate;
pub mod mpv;
pub mod player;

use parking_lot::Mutex;
use player::{impulses::Rooms, Player, PlayerEvent, Session};
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

const IDENTIFIER: &str = "io.github.djdevmoo.froggy";
pub const USER_AGENT: &str = concat!("Froggy/", env!("CARGO_PKG_VERSION"));

/// HTTP client for the online features. Error statuses are returned, not raised.
pub fn http(timeout: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .user_agent(USER_AGENT)
        .build()
        .into()
}

pub struct AppState {
    pub db: Mutex<Connection>,
    pub db_path: PathBuf,
    pub covers_dir: PathBuf,
    /// Lyrics downloaded from the internet.
    pub lyrics_dir: PathBuf,
    /// The audio engine, or why it could not start (shown in the UI).
    pub player: Result<Player, String>,
    pub scanning: Arc<AtomicBool>,
    pub rescan_pending: Arc<AtomicBool>,
    pub exporting: Arc<AtomicBool>,
    pub export_cancel: Arc<AtomicBool>,
    pub scrobbler: Mutex<Sender<lastfm::Msg>>,
    /// The general sound when the current song started.
    pub general_before: Mutex<player::effects::EffectsState>,
}

struct StderrLogger;
impl log::Log for StderrLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("[{}] {}", r.level(), r.args());
        }
    }
    fn flush(&self) {}
}
static LOGGER: StderrLogger = StderrLogger;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Info));

    tauri::Builder::default()
        // Must come first: a second launch just brings this window forward.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let cache_dir = app.path().app_cache_dir()?;
            let covers_dir = cache_dir.join("covers");
            std::fs::create_dir_all(&data_dir)?;
            std::fs::create_dir_all(&covers_dir)?;
            // The configured scope can miss a folder that did not exist at startup.
            app.asset_protocol_scope().allow_directory(&covers_dir, true)?;
            if app.config().identifier == IDENTIFIER {
                // Same parent folders, previous app name.
                let old = |d: &std::path::Path| d.with_file_name(migrate::OLD_IDENTIFIER);
                match migrate::import(&old(&data_dir), &old(&cache_dir), &data_dir, &cache_dir) {
                    Ok(true) => log::info!("library carried over from the previous version"),
                    Ok(false) => {}
                    Err(e) => log::error!("could not carry the old library over: {e}"),
                }
            }
            let db_path = data_dir.join("library.db");
            let conn = library::db::open(&db_path)?;
            let lyrics_dir = data_dir.join("lyrics");
            if let Err(e) = migrate::lyrics_to_files(&conn, &lyrics_dir) {
                log::warn!("lyrics not moved: {e}");
            }
            let scrobbler = lastfm::spawn(db_path.clone(), lastfm::API.into());

            let resource_dir = app.path().resource_dir().ok();
            let rooms = Rooms { cache: cache_dir.join("rooms"), user: data_dir.join("rooms") };
            let player = mpv::load(resource_dir.as_deref())
                .map_err(|e| e.to_string())
                .and_then(|_| {
                    let (a, b) = mpv::client_api_version();
                    log::info!("libmpv loaded, client API {a}.{b}");
                    let sink = event_sink(app.handle().clone(), scrobbler.clone());
                    Player::new(rooms, sink).map_err(|e| e.to_string())
                });
            app.manage(AppState {
                db: Mutex::new(conn),
                db_path,
                covers_dir,
                lyrics_dir,
                player,
                scanning: Arc::default(),
                rescan_pending: Arc::default(),
                exporting: Arc::default(),
                export_cancel: Arc::default(),
                scrobbler: Mutex::new(scrobbler),
                general_before: Mutex::default(),
            });
            // After `manage`, so the restored song also gets its own sound.
            let state = app.state::<AppState>();
            match &state.player {
                Ok(p) => {
                    if let Err(e) = restore(p, &state.db.lock()) {
                        log::warn!("could not restore the last session: {e}");
                    }
                }
                Err(e) => log::error!("audio engine failed to start: {e}"),
            }

            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut last = String::new();
                loop {
                    std::thread::sleep(Duration::from_secs(5));
                    save_session(&handle, &mut last);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::library_info,
            commands::pick_and_add_folder,
            commands::add_folder,
            commands::remove_folder,
            commands::rescan,
            commands::list_albums,
            commands::get_album,
            commands::list_artists,
            commands::list_tracks,
            commands::search,
            commands::album_tracks,
            commands::play_tracks,
            commands::enqueue,
            commands::move_in_queue,
            commands::set_shuffle,
            commands::set_repeat,
            commands::remove_from_queue,
            commands::clear_queue,
            commands::get_queue,
            commands::play_index,
            commands::toggle_pause,
            commands::next_track,
            commands::previous_track,
            commands::seek,
            commands::set_volume,
            commands::player_state,
            commands::get_effects,
            commands::set_effects,
            commands::preview_effects,
            commands::remember_effects,
            commands::list_rooms,
            commands::open_rooms_folder,
            commands::list_presets,
            commands::save_preset,
            commands::delete_preset,
            commands::export_current,
            commands::cancel_export,
            commands::show_in_folder,
            commands::get_lyrics,
            commands::open_lyrics_folder,
            commands::track_quality,
            commands::get_settings,
            commands::set_replaygain,
            commands::set_equalizer,
            commands::set_lyrics_online,
            commands::lastfm_connect,
            commands::lastfm_finish,
            commands::lastfm_enable,
            commands::lastfm_disconnect,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Froggy")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                save_session(app, &mut String::new());
            }
        });
}

/// Saves the queue, position and volume if anything changed since `last`.
fn save_session(app: &tauri::AppHandle, last: &mut String) {
    let Some(state) = app.try_state::<AppState>() else { return };
    let Ok(player) = &state.player else { return };
    let session = player.session();
    let text = serde_json::to_string(&session).unwrap_or_default();
    if text != *last {
        if let Err(e) = library::db::set_setting(&state.db.lock(), "session", &session) {
            log::warn!("could not save the session: {e}");
        }
        *last = text;
    }
}

/// Applies saved sound settings and brings the last queue back, paused.
fn restore(p: &Player, conn: &Connection) -> Result<(), mpv::MpvError> {
    use library::db::{get_setting, tracks_by_ids};
    p.set_replaygain(get_setting(conn, "replaygain").unwrap_or_default())?;
    p.set_equalizer(get_setting(conn, "equalizer").unwrap_or_default())?;
    p.set_effects(get_setting(conn, "effects").unwrap_or_default())?;
    let Some(session) = get_setting::<Session>(conn, "session") else { return Ok(()) };
    let mut tracks = Vec::new();
    for (i, (id, _)) in session.queue.iter().enumerate() {
        // Songs deleted or unplugged since last time are left out.
        if let Some(t) = tracks_by_ids(conn, &[*id]).ok().and_then(|mut v| v.pop()) {
            if std::path::Path::new(&t.path).exists() {
                tracks.push((i, t));
            }
        }
    }
    p.restore(&session, tracks)
}

fn event_sink(app: tauri::AppHandle, scrobbler: Sender<lastfm::Msg>) -> player::EventSink {
    let listener = Mutex::new(lastfm::Listener::default());
    Box::new(move |ev| {
        let _ = match ev {
            PlayerEvent::State(s) => {
                if let Some(play) = listener.lock().update(&s, Instant::now()) {
                    let _ = scrobbler.send(lastfm::Msg::Scrobble(play));
                }
                app.emit("player://state", s)
            }
            PlayerEvent::TrackChanged { index, track } => {
                if let Some(play) = listener.lock().start(track.as_ref(), Instant::now()) {
                    let _ = scrobbler.send(lastfm::Msg::NowPlaying(play));
                }
                let r = app.emit("player://track-changed", serde_json::json!({ "index": index, "track": track }));
                if let Some(t) = &track {
                    commands::apply_track_effects(&app, t);
                }
                r
            }
            PlayerEvent::Error(msg) => app.emit("player://error", msg),
        };
    })
}
