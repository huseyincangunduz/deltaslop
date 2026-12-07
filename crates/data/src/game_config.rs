//! `game.ron`: per-game settings.
//!
//! Only the fields needed so far are defined. Unknown fields are ignored, so a
//! `game.ron` written for a later milestone still loads.

use std::path::Path;

use serde::Deserialize;

use crate::{DataError, SavePolicy};

/// File name of the game settings file inside a game folder.
pub const GAME_CONFIG_FILE: &str = "game.ron";

#[derive(Debug, Clone, PartialEq, Deserialize)]
// `#[serde(default)]` fills every missing field from `GameConfig::default()`,
// so a `game.ron` only has to mention what it wants to change.
#[serde(default)]
pub struct GameConfig {
    /// Window title.
    pub title: String,
    /// Name of the game's save folder. Empty → the game folder's name.
    pub id: String,
    /// Game version, written into save files.
    pub version: String,
    /// Locale the story scripts are written in, e.g. `tr-tr`.
    pub source_lang: String,
    /// Languages the player can choose. Empty → the source language plus
    /// every folder under `lang/`.
    pub languages: Vec<String>,
    /// Size of one world grid tile in pixels.
    pub tile_size: u32,
    /// Room the game starts in (`rooms/<start_room>.tmj`).
    pub start_room: String,
    /// `spawn` object in the start room where the party appears.
    pub start_spawn: String,
    /// Starting party, in order; the first one is the leader.
    pub party: Vec<String>,
    /// Whether the player may change the leader from the menu.
    pub allow_leader_switch: bool,
    /// Emotions characters can have (DESIGN.md §3).
    pub emotions: Vec<String>,
    /// Dialogue font, relative to `assets/fonts/`. Missing → built-in font
    /// (ASCII only) and a warning.
    pub font: String,
    /// Text size in pixels. Pixel fonts look sharp only at a multiple of
    /// the size they were drawn for (often 8 or 16).
    pub font_size: u16,
    /// `false` turns off smoothing (nearest-neighbour filtering) for pixel
    /// fonts; `true` suits ordinary fonts.
    pub font_smooth: bool,
    /// Distance between text lines in pixels. Missing → `font_size + 6`.
    /// The dialogue box grows to fit four lines.
    pub line_height: Option<u16>,
    /// Dialogue typing speed, characters per second.
    pub text_speed: f32,
    /// Seconds to walk one tile.
    pub walk_step_time: f32,
    /// Seconds to run one tile (Shift held).
    pub run_step_time: f32,
    /// Presses shorter than this (seconds) only turn the character.
    pub tap_threshold: f32,
    /// Save policy at the start of a new game (`anywhere`, `points_only`,
    /// `disabled`); scripts change it with `save_mode`.
    pub save_mode: SavePolicy,
    /// Number of manual save slots (the autosave slot comes on top).
    pub save_slots: u32,
    /// Money units, any order (DESIGN.md §3). Empty → plain numbers.
    pub currency: Vec<Currency>,
    /// Battle: how many party members fight (the first ones). The engine
    /// allows at most 20.
    pub battle_party_max: u32,
    /// Share of battle EXP given by damage taken (DESIGN.md §3).
    pub exp_damage_weight: f32,
    /// Soul image in `assets/battle/`; empty → a built-in diamond.
    pub soul_sprite: String,
    /// Sound effect when the default game over screen opens; empty →
    /// silent.
    pub game_over_sfx: String,
    /// Battle tuning: `battle: (soul_speed: 150, ...)`.
    pub battle: crate::battle::BattleSettings,
    /// Volumes, 0.0–1.0.
    pub music_volume: f32,
    pub sfx_volume: f32,
}

/// One money unit: `value` is how many of the smallest unit it is worth.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Currency {
    pub id: String,
    pub value: u64,
}

/// Splits a wallet into units, largest first, e.g. 1234 with
/// altın=100, gümüş=10, bakır=1 → `[(altın, 12), (gümüş, 3), (bakır, 4)]`.
/// Units with a count of zero are left out, unless the wallet is empty:
/// then it is one entry with the smallest unit and 0. Units worth 0 are
/// ignored. Without units the result is empty: show the plain number.
pub fn split_money(wallet: u64, currency: &[Currency]) -> Vec<(String, u64)> {
    let mut units: Vec<&Currency> = currency.iter().filter(|c| c.value > 0).collect();
    // `Reverse` flips the ordering of the key, so this sorts largest first.
    units.sort_by_key(|c| std::cmp::Reverse(c.value));
    let mut left = wallet;
    let mut out = Vec::new();
    for unit in &units {
        let n = left / unit.value;
        left %= unit.value;
        if n > 0 {
            out.push((unit.id.clone(), n));
        }
    }
    if out.is_empty() {
        if let Some(smallest) = units.last() {
            out.push((smallest.id.clone(), 0));
        }
    }
    out
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            title: "deltaslop".to_string(),
            id: String::new(),
            version: "0.0.0".to_string(),
            source_lang: "tr-tr".to_string(),
            languages: Vec::new(),
            tile_size: 32,
            start_room: "start".to_string(),
            start_spawn: "start".to_string(),
            party: Vec::new(),
            allow_leader_switch: true,
            emotions: ["neutral", "happy", "sad", "angry"]
                .map(String::from)
                .to_vec(),
            font: String::new(),
            font_size: 18,
            font_smooth: true,
            line_height: None,
            text_speed: 40.0,
            walk_step_time: 0.2,
            run_step_time: 0.1,
            tap_threshold: 0.08,
            save_mode: SavePolicy::Anywhere,
            save_slots: 3,
            currency: Vec::new(),
            battle_party_max: 4,
            exp_damage_weight: 0.5,
            soul_sprite: String::new(),
            game_over_sfx: String::new(),
            battle: Default::default(),
            music_volume: 0.7,
            sfx_volume: 1.0,
        }
    }
}

impl GameConfig {
    /// Parses `game.ron` text. `path` is only used in error messages.
    pub fn from_ron_str(src: &str, path: &Path) -> Result<Self, DataError> {
        // IMPLICIT_SOME lets optional fields be written as `line_height: 20`
        // instead of `line_height: Some(20)`; `Some(20)` still works.
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(src)
            .map_err(|e| DataError::from_ron(path, e))
    }

    /// Loads `<game_dir>/game.ron`.
    ///
    /// A missing file is not fatal: defaults are used and a warning is logged.
    /// A file that exists but cannot be parsed is an error, because silently
    /// ignoring the author's settings would be more confusing than stopping.
    pub fn load(game_dir: &Path) -> Result<Self, DataError> {
        let path = game_dir.join(GAME_CONFIG_FILE);
        match crate::vfs::read_to_string(&path) {
            Ok(src) => Self::from_ron_str(&src, &path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                log::warn!(
                    "{}: bulunamadı, varsayılan ayarlar kullanılıyor / not found, using defaults",
                    path.display()
                );
                Ok(Self::default())
            }
            Err(source) => Err(DataError::Io { path, source }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> &'static Path {
        Path::new("game.ron")
    }

    #[test]
    fn parses_all_fields() {
        let cfg = GameConfig::from_ron_str(
            r#"(title: "Demo", source_lang: "en-us", tile_size: 16)"#,
            p(),
        )
        .unwrap();
        assert_eq!(cfg.title, "Demo");
        assert_eq!(cfg.source_lang, "en-us");
        assert_eq!(cfg.tile_size, 16);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let cfg = GameConfig::from_ron_str(r#"(title: "Demo")"#, p()).unwrap();
        assert_eq!(cfg.title, "Demo");
        assert_eq!(cfg.tile_size, 32);
        assert_eq!(cfg.source_lang, "tr-tr");
    }

    #[test]
    fn font_settings() {
        let cfg = GameConfig::from_ron_str(r#"(title: "Demo")"#, p()).unwrap();
        assert_eq!((cfg.font_size, cfg.font_smooth), (18, true));
        let cfg = GameConfig::from_ron_str(r#"(font_size: 16, font_smooth: false)"#, p()).unwrap();
        assert_eq!((cfg.font_size, cfg.font_smooth), (16, false));
        assert_eq!(cfg.line_height, None);
        // Optional fields work with and without `Some(...)`.
        let cfg = GameConfig::from_ron_str(r#"(line_height: 20)"#, p()).unwrap();
        assert_eq!(cfg.line_height, Some(20));
        let cfg = GameConfig::from_ron_str(r#"(line_height: Some(30))"#, p()).unwrap();
        assert_eq!(cfg.line_height, Some(30));
    }

    #[test]
    fn battle_settings() {
        let cfg = GameConfig::from_ron_str("()", p()).unwrap();
        assert_eq!((cfg.battle_party_max, cfg.exp_damage_weight), (4, 0.5));
        assert_eq!(cfg.battle.soul_speed, 150.0);
        let cfg = GameConfig::from_ron_str(
            "(battle_party_max: 20, battle: (soul_speed: 200, intro: 0.5))",
            p(),
        )
        .unwrap();
        assert_eq!(cfg.battle_party_max, 20);
        assert_eq!((cfg.battle.soul_speed, cfg.battle.intro), (200.0, 0.5));
        assert_eq!(cfg.battle.invulnerable, 1.0, "missing fields keep defaults");
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let cfg =
            GameConfig::from_ron_str(r#"(title: "Demo", future_thing: [1, 2])"#, p()).unwrap();
        assert_eq!(cfg.title, "Demo");
    }

    #[test]
    fn syntax_error_reports_line_and_column() {
        let err = GameConfig::from_ron_str("(\n    title: \"Demo\",\n    tile_size: ,\n)", p())
            .unwrap_err();
        match &err {
            DataError::Ron { line, col, .. } => {
                assert_eq!(*line, 3);
                assert!(*col > 1);
            }
            other => panic!("unexpected error: {other:?}"),
        }
        assert!(err.to_string().starts_with("game.ron:3:"));
    }

    #[test]
    fn save_settings_and_currency() {
        let cfg = GameConfig::from_ron_str(
            r#"(save_mode: points_only, save_slots: 5,
                currency: [(id: "bakir", value: 1), (id: "altin", value: 100), (id: "gumus", value: 10)])"#,
            p(),
        )
        .unwrap();
        assert_eq!(cfg.save_mode, SavePolicy::PointsOnly);
        assert_eq!(cfg.save_slots, 5);
        let s = |v| {
            split_money(v, &cfg.currency)
                .into_iter()
                .map(|(id, n)| format!("{n} {id}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(s(1234), "12 altin 3 gumus 4 bakir");
        assert_eq!(s(1004), "10 altin 4 bakir");
        assert_eq!(s(0), "0 bakir");
        assert!(split_money(5, &[]).is_empty());
    }

    #[test]
    fn missing_file_falls_back_to_defaults() {
        let dir = std::env::temp_dir().join("deltaslop-test-no-game-ron");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::remove_file(dir.join(GAME_CONFIG_FILE));
        assert_eq!(GameConfig::load(&dir).unwrap(), GameConfig::default());
    }
}
