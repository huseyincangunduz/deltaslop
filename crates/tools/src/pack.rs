//! `deltaslop pack <game_dir>`: checks the game, then writes every file the
//! engine reads into `build/game.pak` (DESIGN.md §5). The runner opens a
//! pak instead of a folder in distribution builds.
//!
//! The pak keeps files by their path in the game folder, so the engine
//! finds them exactly where it would on disk. Tiled JSON is re-written
//! without whitespace; everything else is stored as it is.

use std::path::{Path, PathBuf};

use data::vfs::{relative, Pak};

use crate::check::{self, Report};

/// File types the engine reads. Anything else (Tiled project files,
/// Aseprite sources, notes) stays out of the pak.
const PACKED: &[&str] = &[
    "ron", "story", "tmj", "tsj", "png", "wav", "ogg", "ttf", "otf",
];

pub struct Packed {
    /// The `check` run that came first (it had no errors).
    pub check: Report,
    pub out: PathBuf,
    pub files: usize,
    pub bytes: usize,
    /// Files left out because the engine does not read their type.
    pub skipped: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("{0} hata var, paket yapılmadı / errors found, nothing packed")]
    CheckFailed(usize, Report),
    #[error("{path}: {message}", path = path.display())]
    File { path: PathBuf, message: String },
}

/// Default output: `<game_dir>/build/game.pak`.
pub fn default_out(game_dir: &Path) -> PathBuf {
    game_dir.join("build").join("game.pak")
}

pub fn run(game_dir: &Path, out: &Path) -> Result<Packed, PackError> {
    let report = check::run(game_dir);
    if report.errors() > 0 {
        return Err(PackError::CheckFailed(report.errors(), report));
    }

    let mut pak = Pak::default();
    let mut skipped = Vec::new();
    let mut paths = Vec::new();
    collect(game_dir, &mut paths);
    paths.sort();
    let file_err = |path: &Path, message: String| PackError::File {
        path: path.to_path_buf(),
        message,
    };
    for path in paths {
        let Some(rel) = relative(game_dir, &path) else {
            continue;
        };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !PACKED.contains(&ext) {
            skipped.push(rel);
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| file_err(&path, e.to_string()))?;
        let bytes = if matches!(ext, "tmj" | "tsj") {
            minify_json(&bytes).map_err(|e| file_err(&path, e))?
        } else {
            bytes
        };
        pak.insert(rel, bytes);
    }

    let files = pak.files.len();
    let bytes = pak.to_bytes();
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| file_err(dir, e.to_string()))?;
    }
    std::fs::write(out, &bytes).map_err(|e| file_err(out, e.to_string()))?;
    Ok(Packed {
        check: report,
        out: out.to_path_buf(),
        files,
        bytes: bytes.len(),
        skipped,
    })
}

/// Every file under `dir`, skipping `build/` at the top and hidden
/// entries (`.git`, `.DS_Store`...).
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            // Only the top-level `build` is ours; deeper ones are game data.
            if name == "build" && path.parent() == Some(dir) && dir.join("game.ron").exists() {
                continue;
            }
            collect(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn minify_json(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    serde_json::to_vec(&value).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use data::vfs::Vfs;

    #[test]
    fn packs_the_demo_and_reads_it_back() {
        let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../games/demo");
        let out = std::env::temp_dir().join("deltaslop-pack-test/game.pak");
        let packed = run(&demo, &out).unwrap_or_else(|e| panic!("{e}"));
        assert!(packed.files > 20);

        let pak = Pak::load(&out).unwrap();
        // Read through a pak-backed source rooted somewhere else entirely:
        // nothing may come from the disk.
        let root = PathBuf::from("/nowhere/demo");
        let vfs = Vfs::Pak {
            root: root.clone(),
            pak,
        };
        let config = vfs.read_to_string(&root.join("game.ron")).unwrap();
        assert!(config.contains("start_room"));
        let room = vfs.read_to_string(&root.join("rooms/bahce.tmj")).unwrap();
        assert!(!room.contains("\n "), "tmj should be minified");
        assert!(vfs.is_file(&root.join("story/bahce.story")));
        assert!(vfs.is_dir(&root.join("assets/audio/sfx")));
        assert!(!vfs.is_dir(&root.join("build")));
        let _ = std::fs::remove_dir_all(out.parent().unwrap());
    }
}
