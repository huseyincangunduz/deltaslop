//! Where game files come from: the game folder on disk (development) or a
//! packed `game.pak` (distribution, DESIGN.md §5).
//!
//! Every read of a game file goes through this module. Paths stay normal
//! `game_dir.join(...)` paths everywhere; when a pak is mounted, a path
//! under its root is looked up inside the pak instead of on disk. Paths
//! outside the root (the user's save folder) always use the disk.

use std::collections::BTreeMap;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// First bytes of a pak file; the last byte is the format version.
pub const PAK_MAGIC: &[u8; 8] = b"DSLOPAK\x01";

#[derive(Debug, Error)]
pub enum PakError {
    #[error("{path}: pak okunamadı / could not read pak: {source}", path = path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(
        "{path}: deltaslop pak dosyası değil ya da başka bir sürümle yapılmış; `deltaslop pack` ile yeniden oluşturun / \
         not a deltaslop pak, or made by another version; rebuild it with `deltaslop pack`",
        path = path.display()
    )]
    BadHeader { path: PathBuf },
    #[error("{path}: pak bozuk / pak is corrupt: {message}", path = path.display())]
    Corrupt { path: PathBuf, message: String },
}

/// Every file of a game, by its path relative to the game folder
/// (`rooms/bahce.tmj`, always with `/`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pak {
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Pak {
    pub fn insert(&mut self, rel: impl Into<String>, bytes: Vec<u8>) {
        self.files.insert(rel.into(), bytes);
    }

    pub fn get(&self, rel: &str) -> Option<&[u8]> {
        self.files.get(rel).map(Vec::as_slice)
    }

    /// Magic header + postcard body.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = PAK_MAGIC.to_vec();
        // `to_extend` appends to an existing Vec; serializing a map of
        // strings and byte vectors cannot fail, so the error is impossible.
        out = postcard::to_extend(self, out).unwrap_or_else(|_| PAK_MAGIC.to_vec());
        out
    }

    /// `path` is only used in error messages.
    pub fn from_bytes(bytes: &[u8], path: &Path) -> Result<Self, PakError> {
        let body = bytes
            .strip_prefix(PAK_MAGIC.as_slice())
            .ok_or_else(|| PakError::BadHeader {
                path: path.to_path_buf(),
            })?;
        postcard::from_bytes(body).map_err(|e| PakError::Corrupt {
            path: path.to_path_buf(),
            message: e.to_string(),
        })
    }

    pub fn load(path: &Path) -> Result<Self, PakError> {
        let bytes = std::fs::read(path).map_err(|source| PakError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_bytes(&bytes, path)
    }

    /// Whether `rel` is a folder: some file lives under it.
    fn is_dir(&self, rel: &str) -> bool {
        if rel.is_empty() {
            return !self.files.is_empty();
        }
        let prefix = format!("{rel}/");
        // BTreeMap keys are sorted: the first key at or after the prefix
        // tells whether any key starts with it.
        self.files
            .range(prefix.clone()..)
            .next()
            .is_some_and(|(k, _)| k.starts_with(&prefix))
    }

    /// Names of the files and folders directly inside `rel`, sorted.
    fn children(&self, rel: &str) -> Vec<String> {
        let prefix = if rel.is_empty() {
            String::new()
        } else {
            format!("{rel}/")
        };
        let mut out: Vec<String> = self
            .files
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .filter_map(|(k, _)| k[prefix.len()..].split('/').next().map(String::from))
            .collect();
        out.dedup();
        out
    }
}

/// A game's file source. `Disk` reads the folder as is.
#[derive(Debug)]
pub enum Vfs {
    Disk,
    /// Paths under `root` come from the pak.
    Pak {
        root: PathBuf,
        pak: Pak,
    },
}

impl Vfs {
    /// `Some(rel)` if `path` is inside the pak's root.
    fn rel(&self, path: &Path) -> Option<(&Pak, String)> {
        let Vfs::Pak { root, pak } = self else {
            return None;
        };
        Some((pak, relative(root, path)?))
    }

    pub fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        match self.rel(path) {
            Some((pak, rel)) => pak.get(&rel).map(<[u8]>::to_vec).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "pak içinde yok / not in the pak")
            }),
            None => std::fs::read(path),
        }
    }

    pub fn read_to_string(&self, path: &Path) -> io::Result<String> {
        String::from_utf8(self.read(path)?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    /// Whether `path` is an existing file (folders do not count).
    pub fn is_file(&self, path: &Path) -> bool {
        match self.rel(path) {
            Some((pak, rel)) => pak.get(&rel).is_some(),
            None => path.is_file(),
        }
    }

    pub fn is_dir(&self, path: &Path) -> bool {
        match self.rel(path) {
            Some((pak, rel)) => pak.is_dir(&rel),
            None => path.is_dir(),
        }
    }

    /// Paths of the files and folders directly inside `dir`, sorted. A
    /// missing folder gives an empty list.
    pub fn list(&self, dir: &Path) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = match self.rel(dir) {
            Some((pak, rel)) => pak
                .children(&rel)
                .into_iter()
                .map(|name| dir.join(name))
                .collect(),
            None => std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .collect(),
        };
        out.sort();
        out
    }
}

/// `path` relative to `root` with `..` and `.` resolved, joined with `/`.
/// `None` when `path` is not under `root`.
pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(root).ok()?;
    let mut parts: Vec<&str> = Vec::new();
    for c in rest.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_str()?),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.join("/"))
}

// ---- The process-wide source ----

// `OnceLock` is a global that can be set exactly once and then only read,
// safely from any thread. The game mounts its pak at startup before any
// file is read; tests and tools never mount, so they read the disk.
static MOUNTED: OnceLock<Vfs> = OnceLock::new();
static DISK: Vfs = Vfs::Disk;

/// Serves game files under `root` from `pak` from now on. Can be done once
/// per process; a second call returns `false` and changes nothing.
pub fn mount(root: PathBuf, pak: Pak) -> bool {
    MOUNTED.set(Vfs::Pak { root, pak }).is_ok()
}

/// The active source: the mounted pak, or the disk.
pub fn current() -> &'static Vfs {
    MOUNTED.get().unwrap_or(&DISK)
}

/// Whether the game runs from a pak (distribution build).
pub fn is_packed() -> bool {
    MOUNTED.get().is_some()
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    current().read(path)
}

pub fn read_to_string(path: &Path) -> io::Result<String> {
    current().read_to_string(path)
}

pub fn is_file(path: &Path) -> bool {
    current().is_file(path)
}

pub fn is_dir(path: &Path) -> bool {
    current().is_dir(path)
}

pub fn list(dir: &Path) -> Vec<PathBuf> {
    current().list(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vfs {
        let mut pak = Pak::default();
        pak.insert("game.ron", b"(title: \"x\")".to_vec());
        pak.insert("rooms/a.tmj", b"{}".to_vec());
        pak.insert("rooms/b.tmj", b"{}".to_vec());
        pak.insert("assets/tilesets/t.png", vec![1, 2, 3]);
        pak.insert("lang/en-us/ui.ron", b"{}".to_vec());
        Vfs::Pak {
            root: PathBuf::from("games/x"),
            pak,
        }
    }

    #[test]
    fn relative_resolves_dots() {
        let root = Path::new("games/x");
        assert_eq!(
            relative(root, Path::new("games/x/rooms/../assets/./t.png")).as_deref(),
            Some("assets/t.png")
        );
        assert_eq!(relative(root, Path::new("other/file")), None);
        assert_eq!(relative(root, Path::new("games/x/../y")), None);
    }

    #[test]
    fn reads_and_lists_from_pak() {
        let vfs = sample();
        let root = Path::new("games/x");
        assert_eq!(
            vfs.read_to_string(&root.join("game.ron")).unwrap(),
            "(title: \"x\")"
        );
        // Tileset paths are relative to the map file.
        assert_eq!(
            vfs.read(&root.join("rooms/../assets/tilesets/t.png"))
                .unwrap(),
            [1, 2, 3]
        );
        assert_eq!(
            vfs.read(&root.join("rooms/c.tmj")).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert!(vfs.is_file(&root.join("rooms/a.tmj")));
        assert!(!vfs.is_file(&root.join("rooms")));
        assert!(vfs.is_dir(&root.join("rooms")));
        assert!(vfs.is_dir(&root.join("lang/en-us")));
        assert!(!vfs.is_dir(&root.join("lan")));
        assert_eq!(
            vfs.list(&root.join("rooms")),
            [root.join("rooms/a.tmj"), root.join("rooms/b.tmj")]
        );
        assert_eq!(
            vfs.list(root),
            [
                root.join("assets"),
                root.join("game.ron"),
                root.join("lang"),
                root.join("rooms")
            ]
        );
        assert!(vfs.list(&root.join("nothing")).is_empty());
    }

    #[test]
    fn pak_round_trips_and_rejects_garbage() {
        let Vfs::Pak { pak, .. } = sample() else {
            unreachable!()
        };
        let bytes = pak.to_bytes();
        assert_eq!(Pak::from_bytes(&bytes, Path::new("p")).unwrap(), pak);
        assert!(matches!(
            Pak::from_bytes(b"hello", Path::new("p")),
            Err(PakError::BadHeader { .. })
        ));
        assert!(matches!(
            Pak::from_bytes(&bytes[..bytes.len() - 2], Path::new("p")),
            Err(PakError::Corrupt { .. })
        ));
    }
}
