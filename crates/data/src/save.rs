//! Save files (DESIGN.md §8).
//!
//! A save file is a small header followed by a postcard body:
//!
//! ```text
//! "DSAV"            4 bytes, marks the file as a deltaslop save
//! save_format       u32, little endian
//! body              postcard-encoded `SaveFile` of that format
//! ```
//!
//! postcard is not self-describing: it writes values one after another
//! without field names, so any change to `GameState` changes the layout.
//! Each change bumps [`SAVE_FORMAT`] and adds a step to [`migrate`] that
//! turns the old body into the new one. A format this build does not know
//! is reported as incompatible; it never crashes the game.
//!
//! In debug builds a `.ron` copy is written next to each save, for reading
//! by eye. It is never loaded.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use std::collections::{BTreeMap, HashMap};

use crate::{Dir, GameState, MemberState, SavePolicy, Value};

/// Current layout of [`SaveFile`]. Bump it whenever `SaveFile` or anything
/// inside `GameState` changes, and teach [`migrate`] the old one.
pub const SAVE_FORMAT: u32 = 2;

const MAGIC: [u8; 4] = *b"DSAV";
const HEADER_LEN: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveFile {
    /// `version` from `game.ron` when the file was written.
    pub game_version: String,
    /// Seconds since 1970-01-01 UTC.
    pub saved_at: u64,
    pub state: GameState,
}

impl SaveFile {
    /// Wraps `state` with the current time.
    pub fn new(game_version: &str, state: GameState) -> Self {
        let saved_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Self {
            game_version: game_version.to_string(),
            saved_at,
            state,
        }
    }

    /// Header + body, ready to write to disk.
    pub fn encode(&self) -> Result<Vec<u8>, SaveError> {
        let mut out = Vec::with_capacity(256);
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&SAVE_FORMAT.to_le_bytes());
        let body = postcard::to_stdvec(self).map_err(|e| SaveError::Encode(e.to_string()))?;
        out.extend_from_slice(&body);
        Ok(out)
    }

    /// Reads a save file's bytes. `path` is only used in error messages.
    pub fn decode(bytes: &[u8], path: &Path) -> Result<Self, SaveError> {
        if bytes.len() < HEADER_LEN || bytes[..4] != MAGIC {
            return Err(SaveError::NotASave(path.to_path_buf()));
        }
        let format = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        migrate(format, &bytes[HEADER_LEN..]).map_err(|e| match e {
            MigrateError::Unknown => SaveError::Incompatible {
                path: path.to_path_buf(),
                found: format,
            },
            MigrateError::Corrupt(message) => SaveError::Corrupt {
                path: path.to_path_buf(),
                message,
            },
        })
    }
}

enum MigrateError {
    Unknown,
    Corrupt(String),
}

/// Reads a body written with `format` and brings it up to [`SAVE_FORMAT`].
///
/// When the format changes, keep the old struct as `SaveFileV<n>` in this
/// file and add an arm, e.g. for v2:
///
/// ```ignore
/// 2 => postcard::from_bytes::<SaveFileV2>(body).map(|f| v2_to_v3(f)),
/// 3 => postcard::from_bytes::<SaveFile>(body),
/// ```
///
/// Each old format is read with its own frozen struct and converted one
/// step at a time (v1 → v2 → v3 ...), so every conversion stays small.
fn migrate(format: u32, body: &[u8]) -> Result<SaveFile, MigrateError> {
    let corrupt = |e: postcard::Error| MigrateError::Corrupt(e.to_string());
    match format {
        1 => postcard::from_bytes::<SaveFileV1>(body)
            .map(v1_to_v2)
            .map_err(corrupt),
        2 => postcard::from_bytes::<SaveFile>(body).map_err(corrupt),
        _ => Err(MigrateError::Unknown),
    }
}

// ---- Format 1 (M4): `GameState` without `music`. Frozen: never edit. ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SaveFileV1 {
    game_version: String,
    saved_at: u64,
    state: GameStateV1,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
struct GameStateV1 {
    party: Vec<String>,
    members: HashMap<String, MemberState>,
    wallet: u64,
    inventory: BTreeMap<String, u32>,
    flags: HashMap<String, Value>,
    room_state: HashMap<String, HashMap<String, HashMap<String, Value>>>,
    lang: String,
    current_room: String,
    player_tile: (i32, i32),
    facing: Dir,
    save_policy: SavePolicy,
    play_time: f64,
}

/// v1 → v2: `music` added. Old saves start silent; the room's own music
/// starts the next time a room with music is entered.
fn v1_to_v2(old: SaveFileV1) -> SaveFile {
    let s = old.state;
    SaveFile {
        game_version: old.game_version,
        saved_at: old.saved_at,
        state: GameState {
            party: s.party,
            members: s.members,
            wallet: s.wallet,
            inventory: s.inventory,
            flags: s.flags,
            room_state: s.room_state,
            lang: s.lang,
            current_room: s.current_room,
            player_tile: s.player_tile,
            facing: s.facing,
            save_policy: s.save_policy,
            play_time: s.play_time,
            music: None,
        },
    }
}

#[derive(Debug, Error)]
pub enum SaveError {
    #[error("{path}: kayıt yazılamadı/okunamadı / could not access save: {source}", path = path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path}: kayıt dosyası değil / not a save file", path = .0.display())]
    NotASave(PathBuf),
    #[error(
        "{path}: kayıt biçimi {found} tanınmıyor, bu sürüm {SAVE_FORMAT} okur (oyunun daha yeni bir sürümüyle mi kaydedildi?) / \
         unknown save format {found}, this build reads {SAVE_FORMAT}",
        path = path.display()
    )]
    Incompatible { path: PathBuf, found: u32 },
    #[error("{path}: kayıt bozuk / save is damaged: {message}", path = path.display())]
    Corrupt { path: PathBuf, message: String },
    #[error("kayıt oluşturulamadı / could not encode save: {0}")]
    Encode(String),
}

/// A save slot. Manual slots are numbered from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Auto,
    Manual(u32),
}

impl Slot {
    fn file_stem(self) -> String {
        match self {
            Slot::Auto => "auto".to_string(),
            Slot::Manual(n) => format!("slot{n}"),
        }
    }
}

/// What a slot holds, for the save/load menus.
#[derive(Debug, Clone, PartialEq)]
pub enum SlotStatus {
    Empty,
    Saved(Box<SaveFile>),
    /// Exists but cannot be loaded; the message says why.
    Unreadable(String),
}

/// The folder of one game's saves.
#[derive(Debug, Clone)]
pub struct SaveStore {
    dir: PathBuf,
    /// Also write a `.ron` copy of every save.
    ron_export: bool,
}

impl SaveStore {
    pub fn new(dir: PathBuf, ron_export: bool) -> Self {
        Self { dir, ron_export }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self, slot: Slot) -> PathBuf {
        self.dir.join(format!("{}.sav", slot.file_stem()))
    }

    /// Writes a save. The file is written under a temporary name first and
    /// then renamed, so a crash mid-write never destroys the old save.
    pub fn write(&self, slot: Slot, file: &SaveFile) -> Result<(), SaveError> {
        let io = |path: &Path| {
            let path = path.to_path_buf();
            move |source| SaveError::Io { path, source }
        };
        std::fs::create_dir_all(&self.dir).map_err(io(&self.dir))?;
        let path = self.path(slot);
        let tmp = path.with_extension("sav.tmp");
        std::fs::write(&tmp, file.encode()?).map_err(io(&tmp))?;
        std::fs::rename(&tmp, &path).map_err(io(&path))?;

        if self.ron_export {
            let ron_path = path.with_extension("ron");
            let pretty = ron::ser::PrettyConfig::default();
            match ron::ser::to_string_pretty(file, pretty) {
                Ok(text) => {
                    if let Err(e) = std::fs::write(&ron_path, text) {
                        log::warn!(
                            "{}: RON kopyası yazılamadı / could not write: {e}",
                            ron_path.display()
                        );
                    }
                }
                Err(e) => log::warn!("RON kopyası oluşturulamadı / could not encode: {e}"),
            }
        }
        Ok(())
    }

    /// `Ok(None)` when the slot is empty.
    pub fn read(&self, slot: Slot) -> Result<Option<SaveFile>, SaveError> {
        let path = self.path(slot);
        match std::fs::read(&path) {
            Ok(bytes) => SaveFile::decode(&bytes, &path).map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(SaveError::Io { path, source }),
        }
    }

    pub fn status(&self, slot: Slot) -> SlotStatus {
        match self.read(slot) {
            Ok(None) => SlotStatus::Empty,
            Ok(Some(file)) => SlotStatus::Saved(Box::new(file)),
            Err(e) => {
                log::warn!("{e}");
                SlotStatus::Unreadable(e.to_string())
            }
        }
    }

    /// The most recently written loadable save among the autosave and
    /// manual slots `1..=manual_slots`.
    pub fn latest(&self, manual_slots: u32) -> Option<(Slot, SaveFile)> {
        std::iter::once(Slot::Auto)
            .chain((1..=manual_slots).map(Slot::Manual))
            .filter_map(|slot| match self.status(slot) {
                SlotStatus::Saved(file) => Some((slot, *file)),
                _ => None,
            })
            .max_by_key(|(_, file)| file.saved_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SavePolicy, Value};

    fn state() -> GameState {
        let mut s = GameState {
            wallet: 250,
            current_room: "ev".into(),
            player_tile: (3, -1),
            facing: crate::Dir::Left,
            save_policy: SavePolicy::PointsOnly,
            play_time: 61.5,
            lang: "tr-tr".into(),
            ..Default::default()
        };
        s.join("ada");
        s.member_mut("ada").hp = 7;
        s.give_item("elma", 3);
        s.flags.insert("x".into(), Value::Float(1.5));
        s.flags.insert("y".into(), Value::Str("ç".into()));
        s.set_room_value("ev", "kanepe", "picked", Value::Bool(true));
        s.music = Some("bahce".into());
        s
    }

    #[test]
    fn reads_format_1_saves() {
        let old = SaveFileV1 {
            game_version: "0.4.0".into(),
            saved_at: 7,
            state: GameStateV1 {
                party: vec!["ada".into()],
                wallet: 250,
                current_room: "ev".into(),
                ..Default::default()
            },
        };
        let mut bytes = b"DSAV".to_vec();
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&postcard::to_stdvec(&old).unwrap());
        let file = SaveFile::decode(&bytes, Path::new("old.sav")).unwrap();
        assert_eq!(file.state.wallet, 250);
        assert_eq!(file.state.current_room, "ev");
        assert_eq!(file.state.music, None);
        assert_eq!(file.saved_at, 7);
    }

    /// A fresh, empty folder under the system temp dir.
    fn temp_store(name: &str) -> SaveStore {
        let dir =
            std::env::temp_dir().join(format!("deltaslop-save-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        SaveStore::new(dir, true)
    }

    #[test]
    fn round_trip() {
        let file = SaveFile::new("1.0", state());
        let bytes = file.encode().unwrap();
        assert_eq!(&bytes[..4], b"DSAV");
        assert_eq!(SaveFile::decode(&bytes, Path::new("s")).unwrap(), file);
    }

    #[test]
    fn rejects_other_files_and_formats() {
        let p = Path::new("s.sav");
        assert!(matches!(
            SaveFile::decode(b"hello world", p),
            Err(SaveError::NotASave(_))
        ));
        assert!(matches!(
            SaveFile::decode(b"DS", p),
            Err(SaveError::NotASave(_))
        ));

        let mut bytes = SaveFile::new("1.0", state()).encode().unwrap();
        bytes[4..8].copy_from_slice(&99u32.to_le_bytes());
        let err = SaveFile::decode(&bytes, p).unwrap_err();
        assert!(matches!(err, SaveError::Incompatible { found: 99, .. }));
        assert!(err.to_string().contains("s.sav"));

        let bytes = SaveFile::new("1.0", state()).encode().unwrap();
        assert!(matches!(
            SaveFile::decode(&bytes[..bytes.len() / 2], p),
            Err(SaveError::Corrupt { .. })
        ));
    }

    /// The milestone's acceptance test without a window: collect money,
    /// save, "restart" (a new store on the same folder), load.
    #[test]
    fn money_survives_save_and_load() {
        let store = temp_store("money");
        assert_eq!(store.status(Slot::Manual(1)), SlotStatus::Empty);
        assert!(store.latest(3).is_none());

        let mut s = state();
        s.wallet += 100;
        store
            .write(Slot::Manual(1), &SaveFile::new("1.0", s))
            .unwrap();
        assert!(store.path(Slot::Manual(1)).with_extension("ron").exists());

        let reopened = SaveStore::new(store.dir().to_path_buf(), false);
        let loaded = reopened.read(Slot::Manual(1)).unwrap().unwrap();
        assert_eq!(loaded.state.wallet, 350);
        assert_eq!(loaded.state, {
            let mut s = state();
            s.wallet = 350;
            s
        });
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn latest_picks_the_newest_readable_save() {
        let store = temp_store("latest");
        let at = |t, money| SaveFile {
            game_version: "1".into(),
            saved_at: t,
            state: GameState {
                wallet: money,
                ..Default::default()
            },
        };
        store.write(Slot::Manual(1), &at(10, 1)).unwrap();
        store.write(Slot::Auto, &at(30, 2)).unwrap();
        store.write(Slot::Manual(2), &at(20, 3)).unwrap();
        std::fs::write(store.path(Slot::Manual(3)), b"garbage").unwrap();

        let (slot, file) = store.latest(3).unwrap();
        assert_eq!((slot, file.state.wallet), (Slot::Auto, 2));
        assert!(matches!(
            store.status(Slot::Manual(3)),
            SlotStatus::Unreadable(_)
        ));
        let _ = std::fs::remove_dir_all(store.dir());
    }
}
