//! Last.fm scrobbling with the user's own API key. Plays are stored in the
//! library database first and sent in order, so nothing is lost offline.

use crate::library::{db, models::Track, scan::main_artist};
use crate::player::PlayerState;
use md5::{Digest, Md5};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const API: &str = "https://ws.audioscrobbler.com/2.0/";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    pub api_key: String,
    pub secret: String,
    /// Token waiting for the user's approval in the browser.
    pub token: String,
    pub session_key: String,
    pub username: String,
    pub enabled: bool,
}

impl Account {
    fn active(&self) -> bool {
        self.enabled && !self.session_key.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Play {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration: i64,
    pub timestamp: u64,
}

impl Play {
    fn new(t: &Track) -> Self {
        Play {
            artist: main_artist(&t.artist),
            title: t.title.clone(),
            album: t.album.clone(),
            duration: t.duration_ms / 1000,
            timestamp: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        }
    }
}

pub enum CallError {
    /// Network trouble or a temporary Last.fm problem: try again later.
    Retry(String),
    /// Last.fm refused the request.
    Api(i64, String),
}

impl CallError {
    pub fn message(self) -> String {
        match self {
            CallError::Retry(m) => m,
            CallError::Api(code, m) => format!("Last.fm: {m} (error {code})"),
        }
    }
}

/// Last.fm's request signature: md5 of the sorted parameters plus the secret.
fn sign(params: &[(&str, String)], secret: &str) -> String {
    let mut sorted: Vec<_> = params.iter().collect();
    sorted.sort_by_key(|(k, _)| *k);
    let mut h = Md5::new();
    for (k, v) in sorted {
        h.update(k.as_bytes());
        h.update(v.as_bytes());
    }
    h.update(secret.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn call(base: &str, acc: &Account, method: &str, extra: Vec<(&str, String)>) -> Result<serde_json::Value, CallError> {
    let mut params = vec![("method", method.to_string()), ("api_key", acc.api_key.clone())];
    params.extend(extra);
    let sig = sign(&params, &acc.secret);
    params.push(("api_sig", sig));
    params.push(("format", "json".into()));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .user_agent(crate::USER_AGENT)
        .build()
        .into();
    let mut res = agent
        .post(base)
        .send_form(params.iter().map(|(k, v)| (*k, v.as_str())))
        .map_err(|e| CallError::Retry(format!("Could not reach Last.fm: {e}")))?;
    let body = res.body_mut().read_to_string().map_err(|e| CallError::Retry(e.to_string()))?;
    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|_| CallError::Retry("Last.fm sent an unexpected answer".into()))?;
    if let Some(code) = json["error"].as_i64() {
        let msg = json["message"].as_str().unwrap_or("unknown error").to_string();
        // 8, 11, 16: temporary service problems; 29: rate limit.
        return Err(if [8, 11, 16, 29].contains(&code) { CallError::Retry(msg) } else { CallError::Api(code, msg) });
    }
    Ok(json)
}

/// Step 1: get a token; the user approves it at the returned address.
pub fn begin(base: &str, acc: &Account) -> Result<(String, String), CallError> {
    let r = call(base, acc, "auth.getToken", vec![])?;
    let token = r["token"].as_str().unwrap_or_default().to_string();
    if token.is_empty() || !token.chars().chain(acc.api_key.chars()).all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(CallError::Retry("Last.fm sent an unexpected answer".into()));
    }
    let url = format!("https://www.last.fm/api/auth/?api_key={}&token={token}", acc.api_key);
    Ok((token, url))
}

/// Step 2: swap the approved token for a session. Returns (key, user name).
pub fn finish(base: &str, acc: &Account) -> Result<(String, String), CallError> {
    let r = call(base, acc, "auth.getSession", vec![("token", acc.token.clone())])?;
    let s = &r["session"];
    match (s["key"].as_str(), s["name"].as_str()) {
        (Some(k), Some(n)) => Ok((k.into(), n.into())),
        _ => Err(CallError::Retry("Last.fm sent an unexpected answer".into())),
    }
}

fn play_params(p: &Play, acc: &Account) -> Vec<(&'static str, String)> {
    let mut v = vec![
        ("artist", p.artist.clone()),
        ("track", p.title.clone()),
        ("album", p.album.clone()),
        ("sk", acc.session_key.clone()),
    ];
    if p.duration > 0 {
        v.push(("duration", p.duration.to_string()));
    }
    v
}

/// Decides when a play counts: half the track or 4 minutes of listening,
/// for tracks over 30 seconds. Paused time and skipped parts do not count.
#[derive(Default)]
pub struct Listener {
    play: Option<Play>,
    listened: Duration,
    running_since: Option<Instant>,
}

impl Listener {
    pub fn start(&mut self, track: Option<&Track>, now: Instant) -> Option<Play> {
        self.play = track.map(Play::new);
        self.listened = Duration::ZERO;
        self.running_since = Some(now);
        self.play.clone()
    }

    /// Returns the play once, when it has been heard for long enough.
    pub fn update(&mut self, s: &PlayerState, now: Instant) -> Option<Play> {
        if let Some(t) = self.running_since.take() {
            self.listened += now.duration_since(t);
        }
        if !s.paused && !s.idle {
            self.running_since = Some(now);
        }
        // Real listening time: a track at 2x speed is over in half the time.
        let heard = self.listened.as_secs_f64() * s.speed.max(0.1);
        let p = self.play.as_ref()?;
        if p.duration > 30 && heard >= (p.duration as f64 / 2.0).min(240.0) {
            return self.play.take();
        }
        None
    }
}

pub enum Msg {
    NowPlaying(Play),
    Scrobble(Play),
    /// Account changed or something is waiting: try to send now.
    Wake,
}

/// Starts the background sender.
pub fn spawn(db_path: PathBuf, base: String) -> Sender<Msg> {
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("lastfm".into())
        .spawn(move || {
            let Ok(conn) = db::open(&db_path) else { return };
            let mut retry = Duration::from_secs(5);
            loop {
                let msg = match rx.recv_timeout(retry) {
                    Ok(m) => Some(m),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                let acc: Account = db::get_setting(&conn, "lastfm").unwrap_or_default();
                if !acc.active() {
                    retry = Duration::from_secs(3600);
                    continue;
                }
                match msg {
                    Some(Msg::NowPlaying(p)) => {
                        let _ = call(&base, &acc, "track.updateNowPlaying", play_params(&p, &acc));
                    }
                    Some(Msg::Scrobble(p)) => {
                        if let Err(e) = db::queue_scrobble(&conn, &p) {
                            log::warn!("scrobble not saved: {e}");
                        }
                    }
                    _ => {}
                }
                retry = if flush(&conn, &base, &acc) { Duration::from_secs(3600) } else { Duration::from_secs(300) };
            }
        })
        .expect("spawn lastfm thread");
    tx
}

/// Sends everything that is waiting. False means: try again later.
pub fn flush(conn: &Connection, base: &str, acc: &Account) -> bool {
    for (id, p) in db::pending_scrobbles(conn).unwrap_or_default() {
        let mut params = play_params(&p, acc);
        params.push(("timestamp", p.timestamp.to_string()));
        match call(base, acc, "track.scrobble", params) {
            Ok(_) => {}
            Err(CallError::Retry(m)) => {
                log::warn!("scrobble postponed: {m}");
                return false;
            }
            // 4, 9, 10, 13, 26: key or session trouble. Keep the plays until it is fixed.
            Err(CallError::Api(code, m)) if [4, 9, 10, 13, 26].contains(&code) => {
                log::warn!("Last.fm refused the account: {m}");
                return false;
            }
            Err(CallError::Api(_, m)) => log::warn!("scrobble rejected: {m}"),
        }
        let _ = db::remove_scrobble(conn, id);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_is_sorted_md5() {
        let p = vec![("token", "xyz".to_string()), ("api_key", "abc".into()), ("method", "auth.getSession".into())];
        let expect: String = Md5::digest(b"api_keyabcmethodauth.getSessiontokenxyzsecret").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(sign(&p, "secret"), expect);
    }

    #[test]
    fn counts_only_real_listening() {
        let play = Play { artist: "A".into(), title: "T".into(), album: "".into(), duration: 100, timestamp: 1 };
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        let mut l = Listener { play: Some(play), running_since: Some(t0), ..Default::default() };
        let playing = PlayerState { idle: false, ..Default::default() };
        let paused = PlayerState { paused: true, ..playing.clone() };
        assert!(l.update(&paused, at(30)).is_none());
        assert!(l.update(&playing, at(500)).is_none(), "paused time does not count");
        assert!(l.update(&playing, at(515)).is_none());
        assert!(l.update(&playing, at(521)).is_some());
        assert!(l.update(&playing, at(900)).is_none(), "only once");
    }
}
