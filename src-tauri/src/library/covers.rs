use lofty::picture::{MimeType, PictureType};
use lofty::prelude::*;
use std::path::{Path, PathBuf};

const FOLDER_IMAGES: &[&str] = &["cover", "folder", "front", "album", "albumart"];
const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp"];

/// Finds album art from a few of the album's tracks (embedded art first, then
/// an image file in the album folder) and caches it in `covers_dir`.
/// Returns the cached file path.
pub fn find_cover(tracks: &[String], covers_dir: &Path) -> Option<String> {
    tracks
        .iter()
        .find_map(|t| embedded(Path::new(t)))
        .or_else(|| tracks.iter().find_map(|t| folder_image(Path::new(t))))
        .and_then(|(bytes, ext)| store(&bytes, ext, covers_dir))
        .map(|p| p.to_string_lossy().into_owned())
}

fn embedded(track: &Path) -> Option<(Vec<u8>, &'static str)> {
    let tagged = lofty::read_from_path(track).ok()?;
    let pics: Vec<_> = tagged.tags().iter().flat_map(|t| t.pictures().iter()).collect();
    let pic = pics
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| pics.first())?;
    let ext = match pic.mime_type() {
        Some(MimeType::Png) => "png",
        Some(MimeType::Gif) => "gif",
        Some(MimeType::Bmp) => "bmp",
        _ => sniff(pic.data()),
    };
    Some((pic.data().to_vec(), ext))
}

fn sniff(data: &[u8]) -> &'static str {
    if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if data.len() > 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        "webp"
    } else {
        "jpg"
    }
}

fn folder_image(track: &Path) -> Option<(Vec<u8>, &'static str)> {
    let dir = track.parent()?;
    let entries: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok().map(|e| e.path())).collect();
    for name in FOLDER_IMAGES {
        for p in &entries {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
            if stem.eq_ignore_ascii_case(name) && IMAGE_EXTS.contains(&ext.as_str()) {
                let bytes = std::fs::read(p).ok()?;
                let ext = sniff(&bytes);
                return Some((bytes, ext));
            }
        }
    }
    None
}

fn store(bytes: &[u8], ext: &str, covers_dir: &Path) -> Option<PathBuf> {
    if bytes.is_empty() {
        return None;
    }
    let name = format!("{}.{ext}", &blake3::hash(bytes).to_hex()[..32]);
    let path = covers_dir.join(name);
    if !path.exists() {
        std::fs::create_dir_all(covers_dir).ok()?;
        std::fs::write(&path, bytes).ok()?;
    }
    Some(path)
}
