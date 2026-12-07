//! Characters: `data/characters/<id>.ron`. The id is the file name.
//!
//! ```ron
//! (
//!     name_key: "char_ada",   // translation key of the display name
//!     sprite: "ada",          // sprites/ada-<outfit>.sprite.png
//!     outfit: "default",      // starting outfit
//!     max_hp: 20,             // starting stats
//!     max_mp: 10,
//!     attack: 5,              // battle (COMBAT.md)
//!     defense: 0,
//!     soul_tint: (255, 90, 90), // soul colour while this one is controlled
//!     shot: (every: 0.25, count: 1, speed: 360),
//!     auto_shot: (every: 0.9, power: 0.5, speed: 300),
//! )
//! ```

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::battle::{AutoShotDef, ShotDef};
use crate::DataError;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct CharacterDef {
    /// Not in the file; set from the file name.
    #[serde(skip)]
    pub id: String,
    pub name_key: String,
    /// Base name of the sprite; the outfit is appended: `<sprite>-<outfit>`.
    pub sprite: String,
    pub outfit: String,
    /// Starting maximum HP and MP. Level-up growth is still an open
    /// question (DESIGN.md §12).
    pub max_hp: i32,
    pub max_mp: i32,
    /// Battle stats. Growth with level is still open (DESIGN.md §12).
    pub attack: i32,
    pub defense: i32,
    /// Soul colour (RGB) while this character is controlled; none → white.
    pub soul_tint: Option<(u8, u8, u8)>,
    /// Own shot pattern in the attack phase.
    pub shot: ShotDef,
    /// Shots fired on their own while another member is controlled.
    pub auto_shot: AutoShotDef,
}

impl Default for CharacterDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name_key: String::new(),
            sprite: String::new(),
            outfit: "default".to_string(),
            max_hp: 20,
            max_mp: 10,
            attack: 5,
            defense: 0,
            soul_tint: None,
            shot: ShotDef::default(),
            auto_shot: AutoShotDef::default(),
        }
    }
}

pub fn character_path(game_dir: &Path, id: &str) -> PathBuf {
    game_dir
        .join("data")
        .join("characters")
        .join(format!("{id}.ron"))
}

impl CharacterDef {
    /// Used when a character file is missing: sprite and name key follow the id.
    pub fn fallback(id: &str) -> Self {
        Self {
            id: id.to_string(),
            name_key: format!("char_{id}"),
            sprite: id.to_string(),
            ..Self::default()
        }
    }

    pub fn from_ron_str(src: &str, path: &Path, id: &str) -> Result<Self, DataError> {
        let mut def: CharacterDef = crate::battle::parse(src, path)?;
        def.id = id.to_string();
        if def.sprite.is_empty() {
            def.sprite = id.to_string();
        }
        if def.name_key.is_empty() {
            def.name_key = format!("char_{id}");
        }
        Ok(def)
    }

    /// Loads `data/characters/<id>.ron`. A missing file gives
    /// [`CharacterDef::fallback`] and a warning; a broken file is an error.
    pub fn load(game_dir: &Path, id: &str) -> Result<Self, DataError> {
        let path = character_path(game_dir, id);
        match std::fs::read_to_string(&path) {
            Ok(src) => Self::from_ron_str(&src, &path, id),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                log::warn!(
                    "{}: karakter dosyası yok, varsayılanlar kullanılıyor / character file missing, using defaults",
                    path.display()
                );
                Ok(Self::fallback(id))
            }
            Err(source) => Err(DataError::Io { path, source }),
        }
    }

    /// Loads every `data/characters/*.ron`, sorted by id. Broken files are
    /// logged and skipped (they get defaults when used).
    pub fn load_all(game_dir: &Path) -> Vec<Self> {
        let dir = game_dir.join("data").join("characters");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut defs: Vec<Self> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "ron"))
            .filter_map(|p| {
                let id = p.file_stem()?.to_str()?.to_string();
                match std::fs::read_to_string(&p) {
                    Ok(src) => Self::from_ron_str(&src, &p, &id)
                        .map_err(|e| log::error!("{e}"))
                        .ok(),
                    Err(e) => {
                        log::error!("{}: okunamadı / could not read: {e}", p.display());
                        None
                    }
                }
            })
            .collect();
        defs.sort_by(|a, b| a.id.cmp(&b.id));
        defs
    }

    /// Sprite name for an outfit, e.g. `ada-pajama`.
    pub fn sprite_name(&self, outfit: &str) -> String {
        format!("{}-{outfit}", self.sprite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_fills_defaults() {
        let def = CharacterDef::from_ron_str("()", Path::new("ada.ron"), "ada").unwrap();
        assert_eq!(def.id, "ada");
        assert_eq!(def.sprite, "ada");
        assert_eq!(def.outfit, "default");
        assert_eq!(def.name_key, "char_ada");
        assert_eq!(def.sprite_name("pajama"), "ada-pajama");
        assert_eq!((def.attack, def.soul_tint), (5, None));
        let def = CharacterDef::from_ron_str(
            "(attack: 9, soul_tint: (255, 0, 0), shot: (count: 3, spread_deg: 20))",
            Path::new("ada.ron"),
            "ada",
        )
        .unwrap();
        assert_eq!(def.attack, 9);
        assert_eq!(def.soul_tint, Some((255, 0, 0)));
        assert_eq!((def.shot.count, def.shot.every), (3, 0.25));

        let def = CharacterDef::from_ron_str(
            r#"(sprite: "ada_alt", outfit: "wet")"#,
            Path::new("ada.ron"),
            "ada",
        )
        .unwrap();
        assert_eq!(def.sprite_name(&def.outfit), "ada_alt-wet");
        assert_eq!(def.max_hp, 20);
    }
}
