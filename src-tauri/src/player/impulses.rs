//! Room impulse responses for the convolution reverb.
//!
//! The built-in rooms are synthesised (decaying, darkening stereo noise plus
//! early reflections), so they ship with no licence strings attached. Any
//! other `.wav` placed in the impulses folder (for example from the OpenAIR
//! library) shows up as an extra room.

use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const SAMPLE_RATE: u32 = 48_000;
/// Bump when the synthesis changes so cached files are regenerated.
const VERSION: u32 = 3;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    pub id: String,
    pub name: String,
    pub builtin: bool,
}

struct Spec {
    id: &'static str,
    name: &'static str,
    /// Time for the tail to fall by 60 dB, in seconds.
    rt60: f64,
    predelay_ms: f64,
    /// Brightness at the start and how fast it darkens (seconds).
    cutoff_hz: f64,
    darken_s: f64,
    /// Early reflections: (delay ms, gain) pairs, mirrored with small L/R offsets.
    early: &'static [(f64, f64)],
    width: f64,
}

const SPECS: &[Spec] = &[
    Spec {
        id: "small-room",
        name: "Small room",
        rt60: 0.5,
        predelay_ms: 2.0,
        cutoff_hz: 9000.0,
        darken_s: 0.35,
        early: &[(4.0, 0.7), (7.5, 0.55), (11.0, 0.45), (14.5, 0.35), (19.0, 0.25)],
        width: 0.6,
    },
    Spec {
        id: "hall",
        name: "Hall",
        rt60: 2.6,
        predelay_ms: 22.0,
        cutoff_hz: 7000.0,
        darken_s: 1.1,
        early: &[(9.0, 0.5), (17.0, 0.42), (26.0, 0.36), (33.0, 0.3), (47.0, 0.24), (61.0, 0.18)],
        width: 0.95,
    },
    Spec {
        id: "cathedral",
        name: "Cathedral",
        rt60: 5.8,
        predelay_ms: 45.0,
        cutoff_hz: 5200.0,
        darken_s: 2.2,
        early: &[(21.0, 0.4), (38.0, 0.34), (55.0, 0.3), (79.0, 0.25), (104.0, 0.2), (131.0, 0.16)],
        width: 1.0,
    },
    Spec {
        id: "plate",
        name: "Plate",
        rt60: 2.0,
        predelay_ms: 0.0,
        cutoff_hz: 12000.0,
        darken_s: 2.5,
        early: &[],
        width: 0.85,
    },
];

/// Small deterministic PRNG (xorshift64*), so the rooms sound the same on every machine.
struct Rng(u64);
impl Rng {
    fn next_f64(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let v = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (v >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

fn synthesize(spec: &Spec, decay: f64) -> [Vec<f32>; 2] {
    let sr = SAMPLE_RATE as f64;
    let rt60 = spec.rt60 * decay;
    let tail_s = (rt60 * 1.1).min(8.0);
    let predelay = (spec.predelay_ms / 1000.0 * sr) as usize;
    let len = predelay + (tail_s * sr) as usize;
    let mut out = [vec![0f32; len], vec![0f32; len]];

    for ch in 0..2 {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (spec.id.len() as u64 * 7919) ^ (ch as u64 + 1) * 104_729);
        let mut lp = 0.0f64;
        for i in 0..len - predelay {
            let t = i as f64 / sr;
            let env = (-6.907_755 * t / rt60).exp(); // -60 dB at rt60
            let fade_in = (t / 0.004).min(1.0); // smooth onset of the diffuse tail
            let fc = (spec.cutoff_hz * (-t / spec.darken_s).exp()).max(250.0);
            let a = 1.0 - (-2.0 * std::f64::consts::PI * fc / sr).exp();
            lp += a * (rng.next_f64() - lp);
            out[ch][predelay + i] = (lp * env * fade_in) as f32;
        }
        // Early reflections, slightly different per side for width.
        let side = if ch == 0 { -1.0 } else { 1.0 };
        for (k, (ms, g)) in spec.early.iter().enumerate() {
            let jitter = side * spec.width * (0.6 + 0.25 * k as f64);
            let pos = ((ms + jitter).max(0.5) / 1000.0 * sr) as usize;
            if pos < len {
                out[ch][pos] += (*g * if k % 2 == 0 { 1.0 } else { -0.8 }) as f32;
            }
        }
    }
    // Narrow the image a little for less-wide rooms (mid/side blend).
    if spec.width < 1.0 {
        let w = spec.width as f32;
        for i in 0..len {
            let (l, r) = (out[0][i], out[1][i]);
            let mid = 0.5 * (l + r);
            let side = 0.5 * (l - r) * w;
            out[0][i] = mid + side;
            out[1][i] = mid - side;
        }
    }
    // Normalise energy so every room sits at a similar wet level.
    let energy: f64 = out.iter().flat_map(|c| c.iter()).map(|s| (*s as f64).powi(2)).sum();
    let scale = (1.0 / energy.max(1e-12)).sqrt() as f32 * 0.5;
    for c in out.iter_mut() {
        for s in c.iter_mut() {
            *s *= scale;
        }
    }
    out
}

/// Writes a 32-bit float stereo WAV.
pub fn write_wav(path: &Path, channels: &[Vec<f32>; 2], sample_rate: u32) -> std::io::Result<()> {
    let frames = channels[0].len();
    let data_len = (frames * 2 * 4) as u32;
    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_len).to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 8).to_le_bytes());
    buf.extend_from_slice(&8u16.to_le_bytes());
    buf.extend_from_slice(&32u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..frames {
        buf.extend_from_slice(&channels[0][i].to_le_bytes());
        buf.extend_from_slice(&channels[1][i].to_le_bytes());
    }
    let tmp = path.with_extension("tmp");
    std::fs::File::create(&tmp)?.write_all(&buf)?;
    std::fs::rename(tmp, path)
}

/// Where rooms come from: generated files live in the cache, user files in `user`.
#[derive(Debug, Clone)]
pub struct Rooms {
    pub cache: PathBuf,
    pub user: PathBuf,
}

impl Rooms {
    /// Built-in rooms plus every `.wav` in the user's rooms folder.
    pub fn list(&self) -> Vec<Room> {
        let mut rooms: Vec<Room> =
            SPECS.iter().map(|s| Room { id: s.id.into(), name: s.name.into(), builtin: true }).collect();
        let mut custom: Vec<Room> = std::fs::read_dir(&self.user)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")))
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .map(|name| Room { id: format!("custom:{name}"), name, builtin: false })
            .collect();
        custom.sort_by_key(|r| r.name.to_lowercase());
        rooms.extend(custom);
        rooms
    }

    /// The impulse response file for a room, generated on first use.
    /// `decay` shortens the reverb time (in 5% steps) of built-in rooms.
    pub fn resolve(&self, id: &str, decay: f64) -> Option<PathBuf> {
        if let Some(name) = id.strip_prefix("custom:") {
            // The name must be a plain file name inside the user's folder.
            if Path::new(name).file_name().and_then(|n| n.to_str()) != Some(name) {
                return None;
            }
            return Some(self.user.join(format!("{name}.wav"))).filter(|p| p.exists());
        }
        let spec = SPECS.iter().find(|s| s.id == id)?;
        let step = (decay.clamp(0.2, 1.0) * 20.0).round();
        let path = self.cache.join(format!("{id}-{}.v{VERSION}.wav", (step * 5.0) as u32));
        if !path.exists() {
            std::fs::create_dir_all(&self.cache).ok()?;
            write_wav(&path, &synthesize(spec, step / 20.0), SAMPLE_RATE).ok()?;
        }
        Some(path)
    }

    /// Seconds an export should keep ringing after the track ends.
    pub fn tail(&self, id: &str, decay: f64) -> f64 {
        SPECS.iter().find(|s| s.id == id).map_or(3.0, |s| s.rt60 * decay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooms_decay_and_shorten() {
        for spec in SPECS {
            let ir = synthesize(spec, 1.0);
            let n = ir[0].len();
            let early: f32 = ir[0][..n / 10].iter().map(|s| s.abs()).sum();
            let late: f32 = ir[0][n * 9 / 10..].iter().map(|s| s.abs()).sum();
            assert!(early > late * 50.0, "{} should decay", spec.id);
            assert!(synthesize(spec, 0.5)[0].len() < n);
        }
    }

    #[test]
    fn resolves_builtin_and_custom() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms { cache: dir.path().join("cache"), user: dir.path().to_path_buf() };
        let hall = rooms.resolve("hall", 0.71).unwrap();
        assert!(hall.ends_with("hall-70.v3.wav"), "{hall:?}");
        std::fs::copy(&hall, dir.path().join("My Church.wav")).unwrap();
        assert!(rooms.list().iter().any(|r| r.id == "custom:My Church" && !r.builtin));
        assert!(rooms.resolve("custom:My Church", 1.0).is_some());
        assert!(rooms.resolve("custom:../secret", 1.0).is_none());
        assert!(rooms.resolve("nope", 1.0).is_none());
    }
}
