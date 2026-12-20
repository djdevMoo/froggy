//! End-to-end checks of the scanner and the real audio engine (silent output).
//! They run only when MP_TEST_MUSIC points at a folder of test files holding
//! an album "Test Tones" with one 3-second track per format:
//!   $env:MP_TEST_MUSIC = "C:\path"; cargo test --test playback -- --nocapture --test-threads=1
//! Set MP_TEST_OUT to keep the exported files for listening.

use lofty::prelude::*;
use froggy_lib::library::{db, models::Track, scan};
use froggy_lib::mpv;
use froggy_lib::player::effects::{EffectsState, Equalizer, PitchMode, Reverb};
use froggy_lib::player::impulses::Rooms;
use froggy_lib::player::{export, Player, PlayerEvent, Repeat};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn wait(secs: f64, what: &str, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed().as_secs_f64() < secs {
        if cond() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("timed out waiting for: {what}");
}

struct Setup {
    tmp: tempfile::TempDir,
    album: Vec<Track>,
    rooms: Rooms,
}

struct Print;
impl log::Log for Print {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        if r.target().starts_with("froggy") {
            println!("  {}", r.args());
        }
    }
    fn flush(&self) {}
}

fn setup() -> Option<Setup> {
    let _ = log::set_logger(&Print).map(|()| log::set_max_level(log::LevelFilter::Warn));
    let dir = PathBuf::from(std::env::var_os("MP_TEST_MUSIC")?);
    mpv::load(None).expect("libmpv-2.dll");
    let tmp = tempfile::tempdir().unwrap();
    let mut conn = db::open(&tmp.path().join("library.db")).unwrap();
    let folder = db::add_folder(&conn, &dir.to_string_lossy()).unwrap();
    let covers = tmp.path().join("covers");
    let s = scan::scan_folder(&mut conn, folder, &dir, &covers, |_, _| {}).unwrap();
    assert_eq!(s.failed, 0, "some files could not be read");
    let again = scan::scan_folder(&mut conn, folder, &dir, &covers, |_, _| {}).unwrap();
    assert_eq!((again.added_or_updated, again.unchanged), (0, s.added_or_updated), "rescan is incremental");
    // An unplugged drive keeps its songs.
    scan::scan_folder(&mut conn, folder, Path::new(r"Q:\gone"), &covers, |_, _| {}).unwrap();
    let albums = db::list_albums(&conn, None).unwrap();
    let tones = albums.iter().find(|a| a.title == "Test Tones").expect("album Test Tones");
    assert!(tones.cover_path.is_some());
    let album = db::album_tracks(&conn, tones.id).unwrap();
    // The apostrophe checks path quoting inside the filter graph.
    let rooms = Rooms { cache: tmp.path().join("it's rooms"), user: tmp.path().join("user") };
    Some(Setup { tmp, album, rooms })
}

static ERRORS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn silent_player(rooms: &Rooms) -> Player {
    let sink = |ev| {
        if let PlayerEvent::Error(e) = ev {
            ERRORS.lock().unwrap().push(e);
        }
    };
    Player::with_options(rooms.clone(), Box::new(sink), &[("ao", "null"), ("media-controls", "no")]).expect("player")
}

/// mpv's playlist and the mirror must list the same files in the same order.
fn assert_in_step(p: &Player) {
    let ours: Vec<String> = p.queue().into_iter().map(|t| t.path.replace('/', "\\")).collect();
    let count = p.mpv().get_i64("playlist-count").unwrap();
    let mpvs: Vec<String> = (0..count).map(|i| p.mpv().get_str(&format!("playlist/{i}/filename")).unwrap()).collect();
    assert_eq!(ours, mpvs);
}

fn titles(p: &Player) -> Vec<String> {
    p.queue().into_iter().map(|t| t.title).collect()
}

#[test]
fn plays_every_format() {
    let Some(s) = setup() else { return };
    let codecs: std::collections::BTreeSet<_> = s.album.iter().map(|t| t.codec.as_str()).collect();
    for c in ["MP3", "FLAC", "AAC", "ALAC", "Vorbis", "Opus", "WAV", "AIFF"] {
        assert!(codecs.contains(c), "no {c} track; found {codecs:?}");
    }
    for t in &s.album {
        let q = scan::quality(Path::new(&t.path)).unwrap();
        println!("{q:?}");
        assert!(q.format == t.codec && q.sample_rate.is_some() && q.bitrate.is_some());
        assert_eq!(q.bit_depth.is_some(), ["FLAC", "ALAC", "WAV", "AIFF"].contains(&q.format.as_str()));
    }
    let p = silent_player(&s.rooms);
    for t in &s.album {
        p.play_tracks(vec![t.clone()], 0).unwrap();
        wait(5.0, &t.title, || {
            let st = p.state();
            !st.idle && st.position > 0.3 && st.duration > 2.5
        });
    }
}

#[test]
fn transport_and_queue() {
    let Some(s) = setup() else { return };
    let p = silent_player(&s.rooms);
    p.play_tracks(s.album.clone(), 0).unwrap();
    wait(5.0, "start", || p.state().position > 0.1);
    p.toggle_pause().unwrap();
    wait(2.0, "pause", || p.state().paused);
    let at = p.state().position;
    std::thread::sleep(Duration::from_millis(400));
    assert!((p.state().position - at).abs() < 0.15, "position stands still while paused");

    p.next().unwrap();
    wait(2.0, "next", || p.state().index == 1);
    p.previous().unwrap();
    wait(2.0, "previous", || p.state().index == 0);

    // Reorder in both directions, play next, remove.
    let original = titles(&p);
    p.move_in_queue(0, 3).unwrap();
    assert_eq!(p.queue()[3].title, original[0]);
    assert_eq!(p.state().index, 3, "current track follows");
    assert_in_step(&p);
    p.move_in_queue(3, 0).unwrap();
    assert_eq!(titles(&p), original);
    assert_in_step(&p);
    p.enqueue(vec![s.album[7].clone(), s.album[6].clone()], true).unwrap();
    assert_eq!(titles(&p)[1..3], [s.album[7].title.clone(), s.album[6].title.clone()]);
    assert_in_step(&p);
    p.remove_from_queue(1).unwrap();
    p.remove_from_queue(1).unwrap();
    assert_eq!(titles(&p), original);

    // Queued songs play next, in the order they were queued, also when shuffled.
    p.enqueue(vec![s.album[5].clone()], false).unwrap();
    p.enqueue(vec![s.album[6].clone()], false).unwrap();
    let cued = [s.album[5].title.clone(), s.album[6].title.clone()];
    assert_eq!(titles(&p)[1..3], cued);
    assert_eq!(p.queued()[..4], [false, true, true, false]);
    p.set_shuffle(true).unwrap();
    assert_eq!(titles(&p)[1..3], cued);
    p.enqueue(vec![s.album[4].clone()], false).unwrap();
    assert_eq!(titles(&p)[3], s.album[4].title);
    assert_in_step(&p);
    p.set_shuffle(false).unwrap();
    assert_eq!(titles(&p)[1..3], cued);
    assert_eq!(titles(&p)[4..], original[1..]);
    assert_in_step(&p);
    p.toggle_pause().unwrap();
    p.seek(2.7).unwrap();
    wait(4.0, "queued song starts by itself", || p.current_track().unwrap().title == cued[0]);
    assert_eq!(p.session().queued, [1, 2, 3]);
    for _ in 0..3 {
        p.remove_from_queue(1).unwrap();
    }
    assert_eq!(titles(&p), original);

    // Shuffle keeps the current song, unshuffle restores the order.
    p.play_index(2).unwrap();
    wait(2.0, "index 2", || p.state().index == 2);
    p.set_shuffle(true).unwrap();
    assert_eq!(titles(&p)[0], original[2]);
    assert_ne!(titles(&p), original);
    assert_in_step(&p);
    p.set_shuffle(false).unwrap();
    assert_eq!(titles(&p), original);
    assert_eq!(p.state().index, 2);
    assert_in_step(&p);

    // Moves on by itself, and repeat-one does not.
    p.seek(2.7).unwrap();
    wait(4.0, "auto-advance", || p.state().index == 3);
    p.set_repeat(Repeat::One).unwrap();
    p.seek(2.7).unwrap();
    wait(4.0, "loop", || p.state().position < 1.0 && p.state().position > 0.1);
    assert_eq!(p.state().index, 3);
    p.set_repeat(Repeat::All).unwrap();
    p.play_index(7).unwrap();
    wait(2.0, "last", || p.state().index == 7 && p.state().position > 0.1);
    p.seek(2.7).unwrap();
    wait(4.0, "repeat all", || p.state().index == 0);

    p.clear_queue().unwrap();
    wait(2.0, "idle", || p.state().idle);
}

#[test]
fn session_comes_back_paused() {
    let Some(s) = setup() else { return };
    let a = silent_player(&s.rooms);
    a.play_tracks(s.album.clone(), 4).unwrap();
    wait(5.0, "start", || a.state().position > 0.1);
    a.toggle_pause().unwrap();
    a.seek(1.5).unwrap();
    wait(2.0, "seek", || (a.state().position - 1.5).abs() < 0.2);
    a.set_shuffle(true).unwrap();
    a.set_volume(33.0).unwrap();
    let saved = a.session();

    let b = silent_player(&s.rooms);
    // One song has disappeared in the meantime.
    let tracks: Vec<_> = a.queue().into_iter().enumerate().filter(|(i, _)| *i != 5).collect();
    b.restore(&saved, tracks).unwrap();
    wait(3.0, "position", || (b.state().position - 1.5).abs() < 0.2);
    let st = b.state();
    assert!(st.paused && st.shuffle && st.volume == 33.0 && b.queue().len() == 7, "{st:?}");
    assert_eq!(b.current_track().unwrap().title, s.album[4].title);
    b.set_shuffle(false).unwrap();
    let order: Vec<_> = b.queue().iter().map(|t| t.track_no.unwrap()).collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
}

#[test]
fn large_queue_is_quick() {
    let Some(s) = setup() else { return };
    let p = silent_player(&s.rooms);
    let many: Vec<Track> = (0..10_000).map(|i| s.album[i % 8].clone()).collect();
    let t = Instant::now();
    p.play_tracks(many, 5000).unwrap();
    println!("10,000 tracks queued in {:?}", t.elapsed());
    let t = Instant::now();
    p.set_shuffle(true).unwrap();
    println!("shuffled in {:?}", t.elapsed());
}

fn reverb(room: &str, wet: f64) -> Option<Reverb> {
    Some(Reverb { room: room.into(), wet, decay: 1.0 })
}

#[test]
fn effects_change_live() {
    let Some(s) = setup() else { return };
    let p = silent_player(&s.rooms);
    p.play_tracks(s.album.clone(), 0).unwrap();
    p.set_repeat(Repeat::One).unwrap();
    wait(5.0, "start", || p.state().position > 0.1);
    let eq = Equalizer { enabled: true, gains: [6.0, 4.0, 0.0, 0.0, -3.0, 0.0, 0.0, 2.0, 0.0, 0.0] };
    p.set_equalizer(eq).unwrap();
    // Dragging a slider adjusts the running filters.
    let mut fx = EffectsState { speed: 0.9, pitch_semitones: 1.0, reverb: reverb("hall", 0.2), ..Default::default() };
    p.set_effects(fx.clone()).unwrap();
    let chain = p.mpv().get_str("af").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    for i in 0..10 {
        fx.pitch_semitones = 1.0 + i as f64 / 2.0;
        fx.reverb.as_mut().unwrap().wet = 0.2 + i as f64 / 20.0;
        p.preview_effects(fx.clone()).unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(p.mpv().get_str("af").unwrap(), chain, "not rebuilt while dragging");
    p.set_effects(fx).unwrap();
    assert_ne!(p.mpv().get_str("af").unwrap(), chain, "settled on release");
    for fx in [
        EffectsState { speed: 0.85, reverb: reverb("hall", 0.35), ..Default::default() },
        EffectsState { speed: 1.25, pitch_mode: PitchMode::Locked, pitch_semitones: -2.0, reverb: reverb("plate", 0.6) },
        EffectsState::default(),
    ] {
        p.set_effects(fx.clone()).unwrap();
        wait(2.0, "speed", || (p.state().speed - fx.speed).abs() < 1e-6);
        let at = p.state().position;
        wait(2.0, "still playing", || (p.state().position - at).abs() > 0.2);
        assert!(ERRORS.lock().unwrap().is_empty(), "{fx:?}: {:?}", ERRORS.lock().unwrap());
        assert_eq!(p.mpv().get_f64("volume").unwrap(), 80.0, "fade ends at full volume");
    }
}

#[test]
fn exports_with_effects() {
    let Some(s) = setup() else { return };
    let out = std::env::var_os("MP_TEST_OUT").map(PathBuf::from).unwrap_or(s.tmp.path().to_path_buf());
    let plain = EffectsState::default;
    let cases = [
        ("plain.flac", 0, plain(), 3.0),
        ("slowed.flac", 1, EffectsState { speed: 0.75, ..plain() }, 4.0),
        ("locked.flac", 1, EffectsState { speed: 0.75, pitch_mode: PitchMode::Locked, ..plain() }, 4.0),
        ("octave.flac", 1, EffectsState { pitch_semitones: 12.0, ..plain() }, 3.0),
        ("nightcore.mp3", 2, EffectsState { speed: 1.25, ..plain() }, 2.4),
        ("hall.flac", 1, EffectsState { reverb: reverb("hall", 0.35), ..plain() }, 5.6),
        ("cathedral.flac", 1, EffectsState { reverb: reverb("cathedral", 1.0), ..plain() }, 8.8),
        ("slowed reverb.mp3", 3, EffectsState { speed: 0.85, reverb: reverb("hall", 0.35), ..plain() }, 6.6),
    ];
    for (name, track, effects, seconds) in cases {
        let source = &s.album[track];
        let label = export::label(&effects);
        let dest = out.join(name);
        let job = export::Job { source: (&source.path).into(), dest: dest.clone(), effects, eq: Equalizer::default(), label: label.clone() };
        let mut last = 0.0;
        let r = export::run(&job, &s.rooms, &AtomicBool::new(false), |f| last = f).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((r, last), (export::Outcome::Done, 1.0));
        let f = lofty::read_from_path(&dest).unwrap();
        let got = f.properties().duration().as_secs_f64();
        let title = f.primary_tag().unwrap().title().unwrap().into_owned();
        println!("{name}: {got:.2} s, {title:?}, {} picture(s)", f.primary_tag().unwrap().picture_count());
        assert!((got - seconds).abs() < 0.2, "{name}: {got:.2} s, expected {seconds}");
        assert!(title.starts_with(&source.title) && title.contains(&label));
        assert_eq!(f.primary_tag().unwrap().picture_count(), 1, "cover kept");
    }

    // Refuses to overwrite the original; cancelling leaves nothing behind.
    let src = PathBuf::from(&s.album[1].path);
    let mut job = export::Job { source: src.clone(), dest: src, effects: plain(), eq: Equalizer::default(), label: "".into() };
    assert!(export::run(&job, &s.rooms, &AtomicBool::new(false), |_| {}).is_err());
    job.dest = s.tmp.path().join("cancelled.flac");
    assert_eq!(export::run(&job, &s.rooms, &AtomicBool::new(true), |_| {}), Ok(export::Outcome::Cancelled));
    assert!(!job.dest.exists() && !job.dest.with_extension("flac.part").exists());
}
