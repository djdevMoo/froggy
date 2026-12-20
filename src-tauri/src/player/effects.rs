//! Speed, pitch, reverb and equaliser state, and the single place that turns
//! it into mpv properties and an audio filter chain.

use crate::mpv::{Mpv, MpvError};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PitchMode {
    /// Pitch follows speed, like a tape or vinyl (slowed / nightcore sound).
    #[default]
    Tape,
    /// Speed changes, pitch stays the same (Rubber Band).
    Locked,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reverb {
    /// Room id from `impulses` ("hall", "custom:My Church", ...).
    pub room: String,
    /// 0.0 = dry only, 1.0 = wet only.
    pub wet: f64,
    /// Scales the reverb time (0.2..=1.0).
    pub decay: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectsState {
    pub speed: f64,
    pub pitch_mode: PitchMode,
    /// Extra pitch shift on top of the mode, in semitones.
    pub pitch_semitones: f64,
    pub reverb: Option<Reverb>,
}

impl Default for EffectsState {
    fn default() -> Self {
        EffectsState { speed: 1.0, pitch_mode: PitchMode::Tape, pitch_semitones: 0.0, reverb: None }
    }
}

pub const MIN_SPEED: f64 = 0.5;
pub const MAX_SPEED: f64 = 2.0;

fn finite(v: f64, fallback: f64) -> f64 {
    if v.is_finite() { v } else { fallback }
}

impl EffectsState {
    pub fn clamped(mut self) -> Self {
        self.speed = finite(self.speed, 1.0).clamp(MIN_SPEED, MAX_SPEED);
        self.pitch_semitones = finite(self.pitch_semitones, 0.0).clamp(-12.0, 12.0);
        if let Some(r) = &mut self.reverb {
            r.wet = finite(r.wet, 0.0).clamp(0.0, 1.0);
            r.decay = finite(r.decay, 1.0).clamp(0.2, 1.0);
        }
        self
    }

    fn needs_rubberband(&self) -> bool {
        (self.pitch_mode == PitchMode::Locked && (self.speed - 1.0).abs() > 1e-3) || self.pitch_semitones.abs() > 1e-3
    }
}

pub const EQ_BANDS: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Equalizer {
    pub enabled: bool,
    /// Gain in dB for each of `EQ_BANDS`.
    pub gains: [f64; 10],
}

impl Equalizer {
    pub fn clamped(mut self) -> Self {
        for g in &mut self.gains {
            *g = finite(*g, 0.0).clamp(-12.0, 12.0);
        }
        self
    }

    fn graph(&self) -> Option<String> {
        if !self.enabled || self.gains.iter().all(|g| g.abs() < 0.05) {
            return None;
        }
        // Pull the level down by the largest boost so the EQ cannot clip.
        let boost = self.gains.iter().cloned().fold(0.0, f64::max);
        let mut parts = vec![format!("volume={:.2}dB", -boost)];
        for (f, g) in EQ_BANDS.iter().zip(self.gains) {
            if g.abs() >= 0.05 {
                parts.push(format!("equalizer=f={f}:t=o:w=1:g={g:.2}"));
            }
        }
        Some(parts.join(","))
    }
}

/// Everything that shapes the sound, resolved and ready for mpv.
pub struct Chain<'a> {
    pub effects: &'a EffectsState,
    pub eq: &'a Equalizer,
    /// Impulse response file for `effects.reverb`.
    pub impulse: Option<&'a Path>,
    /// Extra silence (seconds) so the reverb can ring out; exports only.
    pub tail: f64,
}

impl Chain<'_> {
    /// The `af` property value. Empty string means no filters.
    pub fn af(&self) -> String {
        let mut parts = Vec::new();
        if let Some(g) = self.eq.graph() {
            parts.push(format!("@eq:lavfi=[{g}]"));
        }
        if let (Some(r), Some(ir)) = (&self.effects.reverb, self.impulse) {
            if r.wet > 0.001 {
                parts.push(format!("@reverb:lavfi=[{}]", reverb_graph(r.wet, ir, self.tail)));
            }
        }
        // Last, because libavfilter cannot follow a speed change before it.
        if self.effects.needs_rubberband() {
            let scale = 2f64.powf(self.effects.pitch_semitones / 12.0);
            // The "faster" engine keeps all notes level; "finer" drops some on big shifts.
            parts.push(format!("@pitch:rubberband=engine=faster:pitch-scale={scale:.6}"));
        }
        parts.join(",")
    }

    /// Adjusts running filters without rebuilding them, for slider drags.
    /// Only what can change live does; `apply` settles the rest afterwards.
    pub fn tweak(&self, current: &EffectsState, mpv: &Mpv) -> Result<(), MpvError> {
        let new = self.effects;
        mpv.set_f64("speed", new.speed)?;
        if new.pitch_mode != current.pitch_mode {
            return Ok(());
        }
        if current.needs_rubberband() && new.pitch_semitones != current.pitch_semitones {
            let scale = 2f64.powf(new.pitch_semitones / 12.0);
            mpv.command(&["af-command", "pitch", "set-pitch", &format!("{scale:.6}")])?;
        }
        if let (Some(a), Some(b)) = (&current.reverb, &new.reverb) {
            if a.room == b.room && a.wet > 0.001 && self.impulse.is_some() {
                mpv.command(&["af-command", "reverb", "weights", &mix(b.wet), "amix"])?;
            }
        }
        Ok(())
    }

    /// Applies speed, pitch correction and filters to a running mpv instance.
    /// The filter chain is only rebuilt when it differs from `current_af`.
    pub fn apply(&self, mpv: &Mpv, current_af: &str) -> Result<String, MpvError> {
        // Tape mode: let pitch follow speed. Locked mode: rubberband keeps pitch.
        mpv.set_flag("audio-pitch-correction", self.effects.pitch_mode == PitchMode::Locked)?;
        let af = self.af();
        if af != current_af {
            mpv.set_str("af", &af)?;
        }
        mpv.set_f64("speed", self.effects.speed)?;
        Ok(af)
    }
}

/// Quotes a file path for an FFmpeg filter graph option. Single quotes shield
/// it from the graph parser (a literal quote is closed, escaped, reopened);
/// `\:` then escapes the colon for the option parser.
fn lavfi_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/").replace(':', "\\:").replace('\'', r"'\\\''");
    format!("'{s}'")
}

/// Equal-power gains for the dry and the reverberated signal.
fn mix(wet: f64) -> String {
    let angle = wet * std::f64::consts::FRAC_PI_2;
    format!("{:.3} {:.3}", angle.cos(), angle.sin())
}

/// Convolution reverb. `afir` outputs only the reverberated signal, so the
/// track is split and mixed back with it, equal-power, behind a limiter.
fn reverb_graph(wet: f64, ir: &Path, tail: f64) -> String {
    let pad = if tail > 0.0 { format!(",apad=pad_dur={tail:.2}") } else { String::new() };
    format!(
        "aformat=channel_layouts=stereo{pad},asplit[d][s];amovie=filename={},aformat=channel_layouts=stereo[ir];\
         [s][ir]afir=irnorm=2[w];[d][w]amix=inputs=2:weights='{}':normalize=0,alimiter=limit=0.97:level=0",
        lavfi_path(ir),
        mix(wet)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn af(e: &EffectsState, eq: &Equalizer, ir: Option<&Path>) -> String {
        Chain { effects: e, eq, impulse: ir, tail: 0.0 }.af()
    }

    #[test]
    fn default_has_no_filters() {
        assert_eq!(af(&EffectsState::default(), &Equalizer::default(), None), "");
    }

    #[test]
    fn locked_mode_uses_rubberband() {
        let e = EffectsState { speed: 0.85, pitch_mode: PitchMode::Locked, ..Default::default() };
        assert_eq!(af(&e, &Equalizer::default(), None), "@pitch:rubberband=engine=faster:pitch-scale=1.000000");
    }

    #[test]
    fn tape_mode_with_pitch_shift() {
        let e = EffectsState { pitch_semitones: 12.0, ..Default::default() };
        assert_eq!(af(&e, &Equalizer::default(), None), "@pitch:rubberband=engine=faster:pitch-scale=2.000000");
    }

    #[test]
    fn reverb_escapes_windows_path_and_mixes() {
        let e = EffectsState { reverb: Some(Reverb { room: "hall".into(), wet: 0.35, decay: 1.0 }), ..Default::default() };
        let s = af(&e, &Equalizer::default(), Some(Path::new(r"C:\IR\hall.wav")));
        assert!(s.contains(r"amovie=filename='C\:/IR/hall.wav',"), "{s}");
        assert!(s.contains("weights='0.853 0.522'"), "{s}");
    }

    #[test]
    fn equalizer_only_when_enabled() {
        let mut eq = Equalizer::default();
        eq.gains[0] = 6.0;
        eq.gains[9] = -3.0;
        assert_eq!(af(&EffectsState::default(), &eq, None), "");
        eq.enabled = true;
        assert_eq!(
            af(&EffectsState::default(), &eq, None),
            "@eq:lavfi=[volume=-6.00dB,equalizer=f=31:t=o:w=1:g=6.00,equalizer=f=16000:t=o:w=1:g=-3.00]"
        );
    }

    #[test]
    fn clamps_bad_values() {
        let e = EffectsState { speed: 5.0, pitch_semitones: f64::NAN, ..Default::default() }.clamped();
        assert_eq!((e.speed, e.pitch_semitones), (MAX_SPEED, 0.0));
    }
}
