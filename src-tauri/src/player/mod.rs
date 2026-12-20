//! Playback service. One mpv instance plays everything; mpv's own playlist is
//! the queue (that gives gapless playback), and `queue` mirrors it with the
//! library rows so the UI can show titles and covers.

pub mod effects;
pub mod export;
pub mod impulses;

use crate::library::models::Track;
use crate::mpv::{EndReason, Event, Format, Mpv, MpvError, PropValue};
use effects::{Chain, EffectsState, Equalizer};
use impulses::Rooms;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::hash::{BuildHasher, Hasher};
use std::ops::Deref;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ReplayGain {
    #[default]
    Off,
    Track,
    Album,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub paused: bool,
    pub idle: bool,
    /// Seconds into the current track.
    pub position: f64,
    pub duration: f64,
    pub volume: f64,
    /// Index into the queue, -1 when nothing is selected.
    pub index: i64,
    pub speed: f64,
    pub shuffle: bool,
    pub repeat: Repeat,
}

impl Default for PlayerState {
    fn default() -> Self {
        PlayerState {
            paused: false,
            idle: true,
            position: 0.0,
            duration: 0.0,
            volume: 80.0,
            index: -1,
            speed: 1.0,
            shuffle: false,
            repeat: Repeat::Off,
        }
    }
}

#[derive(Debug, Clone)]
pub enum PlayerEvent {
    State(PlayerState),
    TrackChanged { index: i64, track: Option<Track> },
    Error(String),
}

pub type EventSink = Box<dyn Fn(PlayerEvent) + Send + 'static>;

/// Options applied before mpv starts. Audio-only, no config files or key
/// bindings, gapless between tracks, WASAPI output.
const MPV_OPTIONS: &[(&str, &str)] = &[
    ("config", "no"),
    ("terminal", "no"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("osc", "no"),
    ("load-scripts", "no"),
    ("ytdl", "no"),
    ("vid", "no"),
    ("audio-display", "no"),
    ("force-window", "no"),
    ("idle", "yes"),
    ("ao", "wasapi"),
    ("gapless-audio", "weak"),
    ("prefetch-playlist", "yes"),
    ("volume-max", "100"),
    ("volume", "80"),
    ("replaygain", "no"),
    // Windows media overlay and media keys.
    ("media-controls", "yes"),
];

const OBS_PAUSE: u64 = 1;
const OBS_TIME: u64 = 2;
const OBS_DURATION: u64 = 3;
const OBS_POS: u64 = 5;
const OBS_IDLE: u64 = 6;
const OBS_SPEED: u64 = 7;

const EMIT_INTERVAL: Duration = Duration::from_millis(100);

/// A queue entry. `order` is its place in the unshuffled queue.
#[derive(Debug, Clone)]
struct Item {
    order: u64,
    /// Added by hand, so it plays before the rest.
    queued: bool,
    track: Track,
}

/// The queue as saved between launches.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    /// (track id, unshuffled order) in play order.
    pub queue: Vec<(i64, u64)>,
    /// Positions in `queue` that were queued by hand.
    pub queued: Vec<usize>,
    pub index: i64,
    pub position: f64,
    pub volume: f64,
    pub shuffle: bool,
    pub repeat: Repeat,
}

struct Sound {
    effects: EffectsState,
    eq: Equalizer,
    /// The `af` value mpv currently has.
    af: String,
    /// Filters were adjusted live and no longer match `af`.
    tweaked: bool,
}

pub struct Inner {
    mpv: Mpv,
    rooms: Rooms,
    queue: Mutex<Vec<Item>>,
    state: Mutex<PlayerState>,
    sound: Mutex<Sound>,
    /// Serialises queue edits so mpv's playlist and the mirror stay in step.
    edit: Mutex<()>,
    /// Position to jump to once the restored track has loaded.
    resume_at: Mutex<Option<f64>>,
}

pub struct Player(Arc<Inner>);

impl Deref for Player {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

fn random() -> u64 {
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

impl Player {
    pub fn new(rooms: Rooms, sink: EventSink) -> Result<Self, MpvError> {
        Self::with_options(rooms, sink, &[])
    }

    /// Like `new`, with extra mpv options (tests use a silent output).
    pub fn with_options(rooms: Rooms, sink: EventSink, extra: &[(&str, &str)]) -> Result<Self, MpvError> {
        let options: Vec<_> = MPV_OPTIONS.iter().chain(extra).copied().collect();
        let mpv = Mpv::new(&options)?;
        mpv.request_log_messages("warn")?;
        mpv.observe(OBS_PAUSE, "pause", Format::Flag)?;
        mpv.observe(OBS_TIME, "time-pos", Format::Double)?;
        mpv.observe(OBS_DURATION, "duration", Format::Double)?;
        mpv.observe(OBS_POS, "playlist-pos", Format::Int)?;
        mpv.observe(OBS_IDLE, "idle-active", Format::Flag)?;
        mpv.observe(OBS_SPEED, "speed", Format::Double)?;

        let inner = Arc::new(Inner {
            mpv,
            rooms,
            queue: Mutex::default(),
            state: Mutex::default(),
            sound: Mutex::new(Sound { effects: EffectsState::default(), eq: Equalizer::default(), af: String::new(), tweaked: false }),
            edit: Mutex::new(()),
            resume_at: Mutex::new(None),
        });
        let worker = Arc::clone(&inner);
        std::thread::Builder::new()
            .name("mpv-events".into())
            .spawn(move || worker.event_loop(sink))
            .expect("spawn mpv event thread");
        Ok(Player(inner))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Ends the event thread; the last Arc<Inner> then destroys the handle.
        let _ = self.mpv.command(&["quit"]);
        self.mpv.wakeup();
    }
}

impl Inner {
    fn event_loop(&self, sink: EventSink) {
        let mut dirty = true;
        let mut last_emit = Instant::now() - EMIT_INTERVAL;
        loop {
            match self.mpv.wait_event(0.1) {
                Some(Event::Shutdown) => break,
                Some(Event::PropertyChange { id, value, .. }) => {
                    let mut s = self.state.lock();
                    match (id, value) {
                        (OBS_PAUSE, PropValue::Flag(v)) => s.paused = v,
                        (OBS_TIME, PropValue::Double(v)) => s.position = v,
                        (OBS_TIME, PropValue::None) => s.position = 0.0,
                        (OBS_DURATION, PropValue::Double(v)) => s.duration = v,
                        (OBS_DURATION, PropValue::None) => s.duration = 0.0,
                        (OBS_SPEED, PropValue::Double(v)) => s.speed = v,
                        (OBS_IDLE, PropValue::Flag(v)) => s.idle = v,
                        (OBS_POS, PropValue::Int(v)) => s.index = v,
                        _ => {}
                    }
                    dirty = true;
                }
                // Every new file (including gapless transitions) starts here.
                Some(Event::StartFile) => {
                    let (index, track) = {
                        let _g = self.edit.lock(); // wait for a queue edit to finish
                        let index = self.mpv.get_i64("playlist-pos").unwrap_or(-1);
                        self.state.lock().index = index;
                        let q = self.queue.lock();
                        (index, usize::try_from(index).ok().and_then(|i| q.get(i)).map(|i| i.track.clone()))
                    };
                    sink(PlayerEvent::TrackChanged { index, track });
                    dirty = true;
                }
                Some(Event::FileLoaded) => {
                    if let Some(at) = self.resume_at.lock().take() {
                        let _ = self.mpv.command(&["seek", &format!("{at:.3}"), "absolute"]);
                    }
                }
                Some(Event::EndFile(EndReason::Error(code))) => {
                    self.resume_at.lock().take();
                    sink(PlayerEvent::Error(format!("Could not play this file (mpv error {code})")));
                }
                Some(Event::Log { level, prefix, text }) => {
                    log::warn!("mpv [{level}] {prefix}: {text}");
                    // mpv goes on without the filters when it cannot build them.
                    if text.starts_with("Audio filter init") {
                        sink(PlayerEvent::Error("The sound effects could not be applied".into()));
                    }
                }
                _ => {}
            }
            if dirty && last_emit.elapsed() >= EMIT_INTERVAL {
                let s = self.state();
                sink(PlayerEvent::State(s));
                last_emit = Instant::now();
                dirty = false;
            }
        }
    }

    pub fn state(&self) -> PlayerState {
        self.state.lock().clone()
    }

    pub fn queue(&self) -> Vec<Track> {
        self.queue.lock().iter().map(|i| i.track.clone()).collect()
    }

    /// For each queue entry: was it queued by hand?
    pub fn queued(&self) -> Vec<bool> {
        self.queue.lock().iter().map(|i| i.queued).collect()
    }

    pub fn current_track(&self) -> Option<Track> {
        let i = usize::try_from(self.state.lock().index).ok()?;
        self.queue.lock().get(i).map(|i| i.track.clone())
    }

    // ---------- queue ----------

    /// Empties mpv's playlist and fills it with `items`, without starting it.
    fn load(&self, items: Vec<Item>) -> Result<(), MpvError> {
        self.mpv.command(&["playlist-clear"])?;
        // playlist-clear keeps the playing entry; remove it too.
        let _ = self.mpv.command(&["playlist-remove", "current"]);
        self.queue.lock().clear();
        for i in &items {
            self.mpv.command(&["loadfile", &i.track.path, "append"])?;
        }
        *self.queue.lock() = items;
        Ok(())
    }

    /// Replaces the queue with `tracks` and starts playing at `start`.
    pub fn play_tracks(&self, tracks: Vec<Track>, start: usize) -> Result<(), MpvError> {
        let _g = self.edit.lock();
        if tracks.is_empty() {
            return Ok(());
        }
        let mut start = start.min(tracks.len() - 1);
        let mut items: Vec<Item> =
            tracks.into_iter().enumerate().map(|(i, track)| Item { order: i as u64, queued: false, track }).collect();
        if self.state.lock().shuffle {
            items = shuffled(items, start);
            start = 0;
        }
        self.resume_at.lock().take();
        self.load(items)?;
        self.mpv.command(&["playlist-play-index", &start.to_string()])?;
        self.mpv.set_flag("pause", false)
    }

    /// Queues tracks to play after the current song, ahead of the rest of the
    /// album. Songs queued earlier keep their turn unless `first` is set.
    /// Starts playing if nothing was.
    pub fn enqueue(&self, tracks: Vec<Track>, first: bool) -> Result<(), MpvError> {
        let _g = self.edit.lock();
        if tracks.is_empty() {
            return Ok(());
        }
        let state = self.state();
        let current = self.mpv.get_i64("playlist-pos").unwrap_or(-1);
        let (len, at) = {
            let q = self.queue.lock();
            let next = usize::try_from(current + 1).unwrap_or(0).min(q.len());
            let at = match (state.idle, first) {
                (true, _) => q.len(),
                (_, true) => next,
                _ => next + queued_run(&q[next..]),
            };
            (q.len(), at)
        };
        for (k, t) in tracks.iter().enumerate() {
            self.mpv.command(&["loadfile", &t.path, "append"])?;
            if at < len {
                self.mpv.command(&["playlist-move", &(len + k).to_string(), &(at + k).to_string()])?;
            }
        }
        {
            let mut q = self.queue.lock();
            let order = q.iter().map(|i| i.order + 1).max().unwrap_or(0);
            let new = tracks.into_iter().enumerate().map(|(k, track)| Item { order: order + k as u64, queued: true, track });
            q.splice(at..at, new);
            if !state.shuffle {
                renumber(&mut q);
            }
        }
        if state.idle {
            self.mpv.command(&["playlist-play-index", &at.to_string()])?;
            self.mpv.set_flag("pause", false)?;
        }
        Ok(())
    }

    pub fn remove_from_queue(&self, index: usize) -> Result<(), MpvError> {
        let _g = self.edit.lock();
        if index >= self.queue.lock().len() {
            return Ok(());
        }
        self.mpv.command(&["playlist-remove", &index.to_string()])?;
        self.queue.lock().remove(index);
        self.sync_index();
        Ok(())
    }

    /// Moves a queue entry so that it ends up at index `to`.
    pub fn move_in_queue(&self, from: usize, to: usize) -> Result<(), MpvError> {
        let _g = self.edit.lock();
        let len = self.queue.lock().len();
        if from >= len || to >= len || from == to {
            return Ok(());
        }
        // mpv inserts before the given index, counted before the removal.
        let target = if to > from { to + 1 } else { to };
        self.mpv.command(&["playlist-move", &from.to_string(), &target.to_string()])?;
        let mut q = self.queue.lock();
        let item = q.remove(from);
        q.insert(to, item);
        if !self.state.lock().shuffle {
            renumber(&mut q);
        }
        drop(q);
        self.sync_index();
        Ok(())
    }

    pub fn clear_queue(&self) -> Result<(), MpvError> {
        let _g = self.edit.lock();
        self.mpv.command(&["stop"])?;
        self.queue.lock().clear();
        self.sync_index();
        Ok(())
    }

    /// Reads the current index straight from mpv after an edit moved it.
    fn sync_index(&self) {
        let index = self.mpv.get_i64("playlist-pos").unwrap_or(-1);
        self.state.lock().index = index;
    }

    /// Shuffling keeps the current track first and mixes the rest; turning it
    /// off restores the original order. Playback is not interrupted.
    pub fn set_shuffle(&self, on: bool) -> Result<(), MpvError> {
        let _g = self.edit.lock();
        if self.state.lock().shuffle == on {
            return Ok(());
        }
        let mut now = self.queue.lock().clone();
        let current = usize::try_from(self.mpv.get_i64("playlist-pos").unwrap_or(-1)).ok().filter(|c| *c < now.len());
        // Songs queued by hand stay right behind the current one.
        let mut rest = now.clone();
        let run: Vec<Item> = match current {
            Some(c) => {
                let n = queued_run(&rest[c + 1..]);
                rest.drain(c + 1..c + 1 + n).collect()
            }
            None => Vec::new(),
        };
        let playing = current.map(|c| rest[c].order);
        let mut target = if on {
            shuffled(rest, current.unwrap_or(usize::MAX))
        } else {
            rest.sort_by_key(|i| i.order);
            rest
        };
        if let Some(at) = playing.and_then(|p| target.iter().position(|i| i.order == p)) {
            target.splice(at + 1..at + 1, run);
        }
        for (k, want) in target.iter().enumerate() {
            let from = k + now[k..].iter().position(|i| i.order == want.order).expect("same items");
            if from != k {
                self.mpv.command(&["playlist-move", &from.to_string(), &k.to_string()])?;
                let item = now.remove(from);
                now.insert(k, item);
            }
        }
        if !on {
            renumber(&mut target);
        }
        *self.queue.lock() = target;
        self.state.lock().shuffle = on;
        self.sync_index();
        Ok(())
    }

    pub fn set_repeat(&self, repeat: Repeat) -> Result<(), MpvError> {
        self.mpv.set_str("loop-playlist", if repeat == Repeat::All { "inf" } else { "no" })?;
        self.mpv.set_str("loop-file", if repeat == Repeat::One { "inf" } else { "no" })?;
        self.state.lock().repeat = repeat;
        Ok(())
    }

    // ---------- transport ----------

    pub fn play_index(&self, index: usize) -> Result<(), MpvError> {
        self.resume_at.lock().take();
        self.mpv.command(&["playlist-play-index", &index.to_string()])?;
        self.mpv.set_flag("pause", false)
    }

    pub fn toggle_pause(&self) -> Result<(), MpvError> {
        let st = self.state();
        if st.idle {
            if self.queue.lock().is_empty() {
                return Ok(());
            }
            return self.play_index(st.index.max(0) as usize);
        }
        self.mpv.command(&["cycle", "pause"])
    }

    pub fn next(&self) -> Result<(), MpvError> {
        // Fails harmlessly at the end of the queue.
        let _ = self.mpv.command(&["playlist-next", "weak"]);
        Ok(())
    }

    /// Restarts the track if more than 3 s in, otherwise goes to the previous one.
    pub fn previous(&self) -> Result<(), MpvError> {
        let st = self.state();
        if st.position > 3.0 || st.index <= 0 {
            self.seek(0.0)
        } else {
            let _ = self.mpv.command(&["playlist-prev", "weak"]);
            Ok(())
        }
    }

    pub fn seek(&self, seconds: f64) -> Result<(), MpvError> {
        if self.state().idle || !seconds.is_finite() {
            return Ok(());
        }
        let seconds = seconds.max(0.0);
        let result = self.mpv.command(&["seek", &format!("{seconds:.3}"), "absolute"]);
        if result.is_err() && self.mpv.get_f64("time-pos").is_err() {
            // The song is still loading: jump as soon as it is ready.
            *self.resume_at.lock() = Some(seconds);
            return Ok(());
        }
        result
    }

    pub fn set_volume(&self, volume: f64) -> Result<(), MpvError> {
        let volume = if volume.is_finite() { volume.clamp(0.0, 100.0) } else { 80.0 };
        self.state.lock().volume = volume;
        self.mpv.set_f64("volume", volume)
    }

    pub fn set_replaygain(&self, mode: ReplayGain) -> Result<(), MpvError> {
        self.mpv.set_str("replaygain", match mode {
            ReplayGain::Off => "no",
            ReplayGain::Track => "track",
            ReplayGain::Album => "album",
        })
    }

    // ---------- sound ----------

    pub fn rooms(&self) -> &Rooms {
        &self.rooms
    }

    pub fn effects(&self) -> EffectsState {
        self.sound.lock().effects.clone()
    }

    pub fn equalizer(&self) -> Equalizer {
        self.sound.lock().eq.clone()
    }

    pub fn set_effects(&self, effects: EffectsState) -> Result<EffectsState, MpvError> {
        let mut sound = self.sound.lock();
        let effects = effects.clamped();
        let eq = sound.eq.clone();
        self.apply_sound(&mut sound, effects.clone(), eq)?;
        Ok(effects)
    }

    /// Follows a slider while it is being dragged. Call `set_effects` when it
    /// is released.
    pub fn preview_effects(&self, effects: EffectsState) -> Result<(), MpvError> {
        let mut sound = self.sound.lock();
        if self.state().idle {
            return Ok(());
        }
        let effects = effects.clamped();
        let impulse = effects.reverb.as_ref().map(|_| std::path::Path::new(""));
        Chain { effects: &effects, eq: &sound.eq, impulse, tail: 0.0 }.tweak(&sound.effects, &self.mpv)?;
        sound.tweaked |= effects.pitch_semitones != sound.effects.pitch_semitones || effects.reverb != sound.effects.reverb;
        Ok(())
    }

    pub fn set_equalizer(&self, eq: Equalizer) -> Result<Equalizer, MpvError> {
        let mut sound = self.sound.lock();
        let eq = eq.clamped();
        let effects = sound.effects.clone();
        self.apply_sound(&mut sound, effects, eq.clone())?;
        Ok(eq)
    }

    /// Rebuilding the filter chain can click, so the volume dips briefly
    /// around it. Speed alone changes live without touching the chain.
    fn apply_sound(&self, sound: &mut Sound, effects: EffectsState, eq: Equalizer) -> Result<(), MpvError> {
        let impulse = effects.reverb.as_ref().and_then(|r| self.rooms.resolve(&r.room, r.decay));
        let chain = Chain { effects: &effects, eq: &eq, impulse: impulse.as_deref(), tail: 0.0 };
        let st = self.state();
        if std::mem::take(&mut sound.tweaked) {
            sound.af = "tweaked".into(); // forces a rebuild
        }
        let fade = chain.af() != sound.af && !st.idle && !st.paused;
        if fade {
            self.ramp(1.0, 0.0);
        }
        let result = chain.apply(&self.mpv, &sound.af);
        if fade {
            self.ramp(0.0, 1.0);
        }
        sound.af = result?;
        sound.effects = effects;
        sound.eq = eq;
        Ok(())
    }

    fn ramp(&self, from: f64, to: f64) {
        const STEPS: i32 = 6;
        for i in 1..=STEPS {
            let k = from + (to - from) * i as f64 / STEPS as f64;
            let volume = self.state.lock().volume;
            let _ = self.mpv.set_f64("volume", volume * k);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    // ---------- session ----------

    pub fn session(&self) -> Session {
        let st = self.state();
        let pending = *self.resume_at.lock();
        // Before the literal below, which holds the queue lock.
        let queued = self.queued().into_iter().enumerate().filter(|(_, q)| *q).map(|(i, _)| i).collect();
        Session {
            queue: self.queue.lock().iter().map(|i| (i.track.id, i.order)).collect(),
            queued,
            index: st.index,
            position: pending.unwrap_or(st.position),
            volume: st.volume,
            shuffle: st.shuffle,
            repeat: st.repeat,
        }
    }

    /// Brings back a saved queue, paused where it was. `tracks` are the saved
    /// tracks that still exist, with their saved position in the queue.
    pub fn restore(&self, s: &Session, tracks: Vec<(usize, Track)>) -> Result<(), MpvError> {
        self.set_volume(s.volume)?;
        self.set_repeat(s.repeat)?;
        let _g = self.edit.lock();
        self.state.lock().shuffle = s.shuffle;
        let index = tracks.iter().position(|(i, _)| *i as i64 == s.index);
        let items: Vec<Item> = tracks
            .into_iter()
            .map(|(i, track)| Item { order: s.queue[i].1, queued: s.queued.contains(&i), track })
            .collect();
        if items.is_empty() {
            return Ok(());
        }
        self.mpv.set_flag("pause", true)?;
        self.load(items)?;
        if index.is_some() && s.position > 1.0 {
            *self.resume_at.lock() = Some(s.position);
        }
        self.mpv.command(&["playlist-play-index", &index.unwrap_or(0).to_string()])
    }

    /// Raw property access for diagnostics and tests.
    pub fn mpv(&self) -> &Mpv {
        &self.mpv
    }
}

/// How many entries from the start were queued by hand.
fn queued_run(items: &[Item]) -> usize {
    items.iter().take_while(|i| i.queued).count()
}

/// `first` goes to the front, everything else in random order behind it.
fn shuffled(mut items: Vec<Item>, first: usize) -> Vec<Item> {
    let head = (first < items.len()).then(|| items.remove(first));
    items.sort_by_cached_key(|_| random());
    head.into_iter().chain(items).collect()
}

fn renumber(q: &mut [Item]) {
    for (i, item) in q.iter_mut().enumerate() {
        item.order = i as u64;
    }
}
