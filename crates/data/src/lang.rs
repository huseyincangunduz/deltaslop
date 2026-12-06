//! Translations and localized assets (DESIGN.md §5.1, §7).
//!
//! - `lang/<locale>/*.ron` are maps `"id": "text"`. All files of a locale
//!   are merged into one table; scripts use `#line` ids as keys, the engine
//!   uses keys like `char_ada`, `item_elma` and the UI keys in `ui.ron`.
//! - An image `foo.png` may have per-language versions `foo.<locale>.png`
//!   (and `foo.general.png` as the language-neutral one).
//! - The chosen language is a player setting (`settings.ron` in the user's
//!   data folder), not part of a save.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{DataError, GameConfig};

pub fn lang_dir(game_dir: &Path, locale: &str) -> PathBuf {
    game_dir.join("lang").join(locale)
}

/// Languages the player can choose, source language first: `game.ron`
/// `languages` if given, otherwise the source language plus every folder
/// under `lang/`.
pub fn available_locales(game_dir: &Path, config: &GameConfig) -> Vec<String> {
    let mut out = vec![config.source_lang.clone()];
    let listed: Vec<String> = if config.languages.is_empty() {
        let mut found: Vec<String> = std::fs::read_dir(game_dir.join("lang"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().to_str().map(String::from))
            .collect();
        found.sort();
        found
    } else {
        config.languages.clone()
    };
    for l in listed {
        if !out.contains(&l) {
            out.push(l);
        }
    }
    out
}

/// Parses one table file.
pub fn parse_table(src: &str, path: &Path) -> Result<HashMap<String, String>, DataError> {
    ron::from_str(src).map_err(|e| DataError::from_ron(path, e))
}

/// Loads and merges every `lang/<locale>/*.ron`, in file name order.
/// Broken files are logged and skipped; a key defined twice keeps the
/// first and warns. Empty texts are dropped (= not translated yet).
pub fn load_table(game_dir: &Path, locale: &str) -> HashMap<String, String> {
    let dir = lang_dir(game_dir, locale);
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "ron"))
        .collect();
    paths.sort();
    let mut table = HashMap::new();
    for path in paths {
        let parsed = std::fs::read_to_string(&path)
            .map_err(|source| DataError::Io {
                path: path.clone(),
                source,
            })
            .and_then(|src| parse_table(&src, &path));
        match parsed {
            Ok(entries) => {
                for (key, text) in entries {
                    if text.is_empty() {
                        continue;
                    }
                    if table.contains_key(&key) {
                        log::warn!(
                            "{}: '{key}' başka bir dosyada da var, ilki kullanılıyor / defined twice, keeping the first",
                            path.display()
                        );
                        continue;
                    }
                    table.insert(key, text);
                }
            }
            Err(e) => log::error!("{e}"),
        }
    }
    table
}

/// Files to try, in order, for the image `path` when `locales` are the
/// preferred languages: `foo.<l1>.png`, `foo.<l2>.png`..., `foo.png`,
/// `foo.general.png`. For `foo.sprite.png` the locale goes before `.png`:
/// `foo.sprite.<l>.png`.
pub fn localized_candidates(path: &Path, locales: &[&str]) -> Vec<PathBuf> {
    let (Some(stem), Some(ext)) = (
        path.file_stem().and_then(|s| s.to_str()),
        path.extension().and_then(|s| s.to_str()),
    ) else {
        return vec![path.to_path_buf()];
    };
    let with = |middle: &str| path.with_file_name(format!("{stem}.{middle}.{ext}"));
    let mut out: Vec<PathBuf> = locales.iter().map(|l| with(l)).collect();
    out.push(path.to_path_buf());
    out.push(with("general"));
    out.dedup();
    out
}

/// Player settings kept outside save files.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Chosen language; `None` = the game's source language.
    pub lang: Option<String>,
}

impl Settings {
    /// A missing file gives defaults; a broken one is logged and ignored.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(src) => ron::from_str(&src).unwrap_or_else(|e| {
                log::warn!("{}", DataError::from_ron(path, e));
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), DataError> {
        let io = |source| DataError::Io {
            path: path.to_path_buf(),
            source,
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let text =
            ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).unwrap_or_default();
        std::fs::write(path, text).map_err(io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("deltaslop-lang-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn candidates_in_order() {
        let c = localized_candidates(Path::new("a/sign.png"), &["en-us", "tr-tr"]);
        let names: Vec<String> = c
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "sign.en-us.png",
                "sign.tr-tr.png",
                "sign.png",
                "sign.general.png"
            ]
        );
        let c = localized_candidates(Path::new("tabela.sprite.png"), &["en-us"]);
        assert_eq!(c[0], Path::new("tabela.sprite.en-us.png"));
    }

    #[test]
    fn tables_merge_and_skip_empty_and_broken() {
        let game = temp_dir("tables");
        let en = lang_dir(&game, "en-us");
        std::fs::create_dir_all(&en).unwrap();
        std::fs::write(en.join("a.ron"), r#"{"x": "X", "bos": ""}"#).unwrap();
        std::fs::write(en.join("b.ron"), r#"{"x": "other", "y": "Y"}"#).unwrap();
        std::fs::write(en.join("c.ron"), "{ broken").unwrap();
        let t = load_table(&game, "en-us");
        assert_eq!(t.get("x").map(String::as_str), Some("X"));
        assert_eq!(t.get("y").map(String::as_str), Some("Y"));
        assert!(!t.contains_key("bos"));
        assert!(load_table(&game, "fr-fr").is_empty());

        let config = GameConfig {
            source_lang: "tr-tr".into(),
            ..Default::default()
        };
        std::fs::create_dir_all(lang_dir(&game, "tr-tr")).unwrap();
        assert_eq!(available_locales(&game, &config), ["tr-tr", "en-us"]);
        let config = GameConfig {
            languages: vec!["de-de".into(), "tr-tr".into()],
            ..config
        };
        assert_eq!(available_locales(&game, &config), ["tr-tr", "de-de"]);
        let _ = std::fs::remove_dir_all(&game);
    }

    #[test]
    fn settings_round_trip() {
        let dir = temp_dir("settings");
        let path = dir.join("sub").join("settings.ron");
        assert_eq!(Settings::load(&path), Settings::default());
        let s = Settings {
            lang: Some("en-us".into()),
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
