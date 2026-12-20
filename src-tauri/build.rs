use std::path::{Path, PathBuf};

fn main() {
    copy_libmpv();
    tauri_build::build();
}

/// Copies libmpv/libmpv-2.dll next to the compiled exe (target/<profile>/),
/// so `tauri dev`, `cargo run` and `cargo test` all find it.
/// The installer gets it through `bundle.resources` in tauri.conf.json.
fn copy_libmpv() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest.join("libmpv").join("libmpv-2.dll");
    println!("cargo:rerun-if-changed={}", src.display());

    if !src.exists() {
        panic!(
            "\n\nlibmpv-2.dll is missing at {}.\nRun:  npm run fetch-libmpv\n\n",
            src.display()
        );
    }

    // OUT_DIR = target/<profile>/build/<pkg>-<hash>/out  ->  target/<profile>
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let Some(profile_dir) = out_dir.ancestors().nth(3) else { return };
    copy_if_changed(&src, &profile_dir.join("libmpv-2.dll"));
    // cargo test binaries live in target/<profile>/deps
    copy_if_changed(&src, &profile_dir.join("deps").join("libmpv-2.dll"));
}

fn copy_if_changed(src: &Path, dst: &Path) {
    let same = match (std::fs::metadata(src), std::fs::metadata(dst)) {
        (Ok(a), Ok(b)) => a.len() == b.len() && a.modified().ok() <= b.modified().ok(),
        _ => false,
    };
    if !same {
        if let Some(parent) = dst.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::copy(src, dst) {
            println!("cargo:warning=could not copy libmpv-2.dll to {}: {e}", dst.display());
        }
    }
}
