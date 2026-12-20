//! Renders a track with its effects to a new file. A second mpv instance runs
//! in encoding mode with the same filter chain as playback, so the file sounds
//! exactly like what was heard.

use super::effects::{Chain, EffectsState, Equalizer};
use super::impulses::Rooms;
use crate::mpv::{EndReason, Event, Mpv};
use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::Tag;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Job {
    pub source: PathBuf,
    /// `.flac` or `.mp3`; decides the format.
    pub dest: PathBuf,
    pub effects: EffectsState,
    pub eq: Equalizer,
    /// Added to the title tag, e.g. "slowed + reverb".
    pub label: String,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done,
    Cancelled,
}

pub fn run(job: &Job, rooms: &Rooms, cancel: &AtomicBool, mut progress: impl FnMut(f64)) -> Result<Outcome, String> {
    let ext = job.dest.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let codec: &[(&str, &str)] = match ext.as_str() {
        "flac" => &[("of", "flac"), ("oac", "flac")],
        "mp3" => &[("of", "mp3"), ("oac", "libmp3lame"), ("oacopts", "b=320k")],
        _ => return Err("Exports can be .flac or .mp3".into()),
    };
    if let (Ok(a), Ok(b)) = (job.source.canonicalize(), job.dest.canonicalize()) {
        if a == b {
            return Err("Choose a different name: that is the original file".into());
        }
    }

    // Written under a temporary name, so a failed export never leaves a
    // broken file behind or damages an existing one.
    let part = job.dest.with_extension(format!("{ext}.part"));
    let result = encode(job, &part, codec, rooms, cancel, &mut progress);
    if !matches!(result, Ok(Outcome::Done)) {
        let _ = std::fs::remove_file(&part);
        return result;
    }
    if let Err(e) = copy_tags(job, &part) {
        log::warn!("export: could not write tags: {e}");
    }
    std::fs::rename(&part, &job.dest).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("Could not save the file: {e}")
    })?;
    progress(1.0);
    Ok(Outcome::Done)
}

fn encode(
    job: &Job,
    part: &Path,
    codec: &[(&str, &str)],
    rooms: &Rooms,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(f64),
) -> Result<Outcome, String> {
    let out = part.to_string_lossy();
    let mut options = vec![
        ("config", "no"),
        ("terminal", "no"),
        ("load-scripts", "no"),
        ("ytdl", "no"),
        ("vid", "no"),
        ("audio-display", "no"),
        ("idle", "once"),
        ("media-controls", "no"),
        ("o", out.as_ref()),
    ];
    options.extend_from_slice(codec);
    let mpv = Mpv::new(&options).map_err(|e| e.to_string())?;
    mpv.request_log_messages("error").map_err(|e| e.to_string())?;

    let reverb = job.effects.reverb.as_ref();
    let impulse = reverb.and_then(|r| rooms.resolve(&r.room, r.decay));
    let tail = reverb.map_or(0.0, |r| rooms.tail(&r.room, r.decay));
    Chain { effects: &job.effects, eq: &job.eq, impulse: impulse.as_deref(), tail }
        .apply(&mpv, "")
        .map_err(|e| e.to_string())?;
    mpv.command(&["loadfile", &job.source.to_string_lossy()]).map_err(|e| e.to_string())?;

    let mut finished = false;
    let mut first_error = String::new();
    loop {
        match mpv.wait_event(0.1) {
            Some(Event::Shutdown) => break,
            Some(Event::EndFile(EndReason::Eof)) => finished = true,
            Some(Event::EndFile(EndReason::Error(code))) => {
                return Err(if first_error.is_empty() { format!("Export failed (mpv error {code})") } else { first_error });
            }
            Some(Event::Log { text, .. }) => {
                log::warn!("export: {text}");
                if first_error.is_empty() {
                    first_error = text;
                }
            }
            _ => {}
        }
        if cancel.load(Ordering::SeqCst) {
            return Ok(Outcome::Cancelled);
        }
        if let Ok(p) = mpv.get_f64("percent-pos") {
            progress((p / 100.0).clamp(0.0, 0.99));
        }
    }
    drop(mpv); // flushes the encoder and closes the file
    let written = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    if finished && written > 0 {
        Ok(Outcome::Done)
    } else if first_error.is_empty() {
        Err("Export failed".into())
    } else {
        Err(first_error)
    }
}

/// Copies the original's tags and cover, with the label added to the title.
fn copy_tags(job: &Job, file: &Path) -> Result<(), String> {
    let source = lofty::read_from_path(&job.source).map_err(|e| e.to_string())?;
    let mut out = lofty::probe::Probe::open(file)
        .and_then(|p| p.guess_file_type().map_err(Into::into))
        .and_then(|p| p.read())
        .map_err(|e| e.to_string())?;
    let mut tag = Tag::new(out.primary_tag_type());
    if let Some(src) = source.primary_tag().or_else(|| source.first_tag()) {
        for key in [
            ItemKey::AlbumArtist,
            ItemKey::AlbumTitle,
            ItemKey::TrackArtist,
            ItemKey::Genre,
            ItemKey::TrackNumber,
            ItemKey::RecordingDate,
        ] {
            if let Some(v) = src.get_string(key) {
                tag.insert_text(key, v.to_string());
            }
        }
        if let Some(p) = src.pictures().first() {
            tag.push_picture(p.clone());
        }
    }
    let title = source
        .primary_tag()
        .or_else(|| source.first_tag())
        .and_then(|t| t.title().map(|t| t.into_owned()))
        .or_else(|| job.source.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_default();
    tag.set_title(if job.label.is_empty() { title } else { format!("{title} ({})", job.label) });
    out.clear();
    out.insert_tag(tag);
    out.save_to_path(file, WriteOptions::default()).map_err(|e| e.to_string())
}

/// Short description of the sound, used for the file name and title.
pub fn label(e: &EffectsState) -> String {
    let mut parts = Vec::new();
    if e.speed < 0.995 {
        parts.push("slowed");
    } else if e.speed > 1.005 {
        parts.push("sped up");
    }
    if e.pitch_semitones.abs() > 1e-3 {
        parts.push("pitched");
    }
    if e.reverb.as_ref().is_some_and(|r| r.wet > 0.001) {
        parts.push("reverb");
    }
    parts.join(" + ")
}
