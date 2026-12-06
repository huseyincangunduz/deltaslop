//! Characters: `data/characters/<id>.ron`. The id is the file name.
//!
//! ```ron
//! (
//!     name_key: "char_ada",   // translation key of the display name
//!     sprite: "ada",          // sprites/ada-<outfit>.sprite.png
//!     outfit: "default",      // starting outfit
//! )
//! ```

use std::path::{Path, PathBuf};

use serde::Deserialize;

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
}

impl Default for CharacterDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name_key: String::new(),
            sprite: String::new(),
            outfit: "default".to_string(),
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
        let mut def: CharacterDef = ron::from_str(src).map_err(|e| DataError::from_ron(path, e))?;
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

        let def = CharacterDef::from_ron_str(
            r#"(sprite: "ada_alt", outfit: "wet")"#,
            Path::new("ada.ron"),
            "ada",
        )
        .unwrap();
        assert_eq!(def.sprite_name(&def.outfit), "ada_alt-wet");
    }
}
