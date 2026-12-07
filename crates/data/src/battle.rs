//! Battle data (COMBAT.md §5): enemies, bullet patterns and encounters.
//! Each lives in `data/<kind>/<id>.ron`; the id is the file name.
//!
//! ```ron
//! // data/enemies/haydut.ron
//! (
//!     name_key: "enemy_haydut",
//!     hp: 120, attack: 8, defense: 2, exp: 20, money: 50,
//!     sprite: "haydut",                // assets/battle/haydut.png
//!     patterns: ["yayilan_bicak"],     // defense phases, in turn
//!     // Its soul in the arena during the attack phase.
//!     soul: (behavior: Flee, speed: 70, radius: 7, color: (230, 80, 80)),
//! )
//!
//! // data/patterns/yayilan_bicak.ron
//! (
//!     duration: 6.0,
//!     emitters: [
//!         (at: Enemy, start: 0.0, every: 0.4, count: 5, spread_deg: 60,
//!          speed: 140, bullet: "bicak", aim: AtPlayer),
//!     ],
//! )
//!
//! // data/encounters/haydutlar.ron
//! (
//!     enemies: ["haydut", "haydut"],
//!     background: "orman",             // assets/battle/bg/orman.png
//!     music: "savas",
//!     attack_time: 6.0,                // seconds of each attack phase
//! )
//! ```

use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::DataError;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct EnemyDef {
    /// Not in the file; set from the file name.
    #[serde(skip)]
    pub id: String,
    /// Translation key of the display name; empty → `enemy_<id>`.
    pub name_key: String,
    pub hp: i32,
    /// Damage of each bullet before the member's defense.
    pub attack: i32,
    pub defense: i32,
    pub exp: u64,
    /// Added to the wallet on a win, in the smallest money unit.
    pub money: u64,
    /// `assets/battle/<sprite>.png`; empty → the id.
    pub sprite: String,
    /// Patterns played in the defense phases, one after another.
    pub patterns: Vec<String>,
    /// Its soul in the arena during the attack phase.
    pub soul: EnemySoulDef,
}

/// How an enemy's soul moves in the attack phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum SoulBehavior {
    /// Runs from the player's soul when it comes close; wanders otherwise.
    Flee,
    /// Drifts to random points of the arena.
    Wander,
    /// Comes at the player's soul; touching it hurts like a bullet.
    Chase,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct EnemySoulDef {
    pub behavior: SoulBehavior,
    /// Pixels per second.
    pub speed: f32,
    /// Hit radius in pixels.
    pub radius: f32,
    /// RGB; none → red.
    pub color: Option<(u8, u8, u8)>,
    /// `Flee`: starts running when the player's soul is this close (px).
    pub flee_range: f32,
    /// `Flee`/`Wander`: seconds before picking a new point to drift to.
    pub wander_time: f32,
}

impl Default for EnemySoulDef {
    fn default() -> Self {
        Self {
            behavior: SoulBehavior::Flee,
            speed: 70.0,
            radius: 7.0,
            color: None,
            flee_range: 90.0,
            wander_time: 2.0,
        }
    }
}

impl Default for EnemyDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name_key: String::new(),
            hp: 30,
            attack: 3,
            defense: 0,
            exp: 5,
            money: 0,
            sprite: String::new(),
            patterns: Vec::new(),
            soul: EnemySoulDef::default(),
        }
    }
}

impl EnemyDef {
    /// Used when an enemy file is missing.
    pub fn fallback(id: &str) -> Self {
        let mut def = Self {
            id: id.to_string(),
            ..Self::default()
        };
        def.fill_names();
        def
    }

    fn fill_names(&mut self) {
        if self.name_key.is_empty() {
            self.name_key = format!("enemy_{}", self.id);
        }
        if self.sprite.is_empty() {
            self.sprite = self.id.clone();
        }
    }

    pub fn from_ron_str(src: &str, path: &Path, id: &str) -> Result<Self, DataError> {
        let mut def: Self = parse(src, path)?;
        def.id = id.to_string();
        def.fill_names();
        Ok(def)
    }

    /// Loads `data/enemies/<id>.ron`. Missing → [`EnemyDef::fallback`] and
    /// a warning; a broken file is an error.
    pub fn load(game_dir: &Path, id: &str) -> Result<Self, DataError> {
        match read(game_dir, "enemies", id)? {
            Some((src, path)) => Self::from_ron_str(&src, &path, id),
            None => {
                log::warn!(
                    "data/enemies/{id}.ron: düşman dosyası yok, varsayılanlar kullanılıyor / enemy file missing, using defaults"
                );
                Ok(Self::fallback(id))
            }
        }
    }
}

/// Where an emitter fires from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum EmitFrom {
    /// The enemy that plays the pattern.
    Enemy,
    /// A random point along that edge of the arena.
    Top,
    Bottom,
    Left,
    Right,
}

/// Which way a volley goes; `spread_deg` fans it out around this.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub enum Aim {
    /// Towards the soul at the moment of firing.
    AtPlayer,
    /// Straight into the arena, away from the edge it starts on
    /// (down for `Enemy` and `Top`).
    Inward,
    /// Degrees: 0 = right, 90 = down.
    Angle(f32),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Emitter {
    pub at: EmitFrom,
    /// Seconds into the pattern of the first volley.
    pub start: f32,
    /// Seconds between volleys; 0 → only one volley.
    pub every: f32,
    /// Bullets per volley.
    pub count: u32,
    /// Angle the volley fans out over.
    pub spread_deg: f32,
    /// Pixels per second.
    pub speed: f32,
    /// `assets/battle/bullets/<bullet>.png`; missing → a plain dot.
    pub bullet: String,
    pub aim: Aim,
    /// Hit radius in pixels.
    pub radius: f32,
}

impl Default for Emitter {
    fn default() -> Self {
        Self {
            at: EmitFrom::Enemy,
            start: 0.0,
            every: 0.5,
            count: 1,
            spread_deg: 0.0,
            speed: 120.0,
            bullet: String::new(),
            aim: Aim::AtPlayer,
            radius: 4.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct PatternDef {
    #[serde(skip)]
    pub id: String,
    /// Length of the defense phase in seconds.
    pub duration: f32,
    pub emitters: Vec<Emitter>,
}

impl Default for PatternDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            duration: 6.0,
            emitters: Vec::new(),
        }
    }
}

impl PatternDef {
    pub fn from_ron_str(src: &str, path: &Path, id: &str) -> Result<Self, DataError> {
        let mut def: Self = parse(src, path)?;
        def.id = id.to_string();
        Ok(def)
    }

    /// Loads `data/patterns/<id>.ron`; `Ok(None)` when the file is missing.
    pub fn load(game_dir: &Path, id: &str) -> Result<Option<Self>, DataError> {
        read(game_dir, "patterns", id)?
            .map(|(src, path)| Self::from_ron_str(&src, &path, id))
            .transpose()
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct EncounterDef {
    #[serde(skip)]
    pub id: String,
    /// Enemy ids; the same id may appear more than once.
    pub enemies: Vec<String>,
    /// `assets/battle/bg/<background>.png`; empty → plain black.
    pub background: String,
    /// Music id; empty → keep what plays. `battle ... music <id>` wins.
    pub music: String,
    /// Seconds of each attack phase.
    pub attack_time: f32,
}

impl Default for EncounterDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            enemies: Vec::new(),
            background: String::new(),
            music: String::new(),
            attack_time: 6.0,
        }
    }
}

impl EncounterDef {
    pub fn from_ron_str(src: &str, path: &Path, id: &str) -> Result<Self, DataError> {
        let mut def: Self = parse(src, path)?;
        def.id = id.to_string();
        Ok(def)
    }

    /// Loads `data/encounters/<id>.ron`. Without that file, an enemy with
    /// the same id makes a one-enemy encounter (`battle haydut` needs only
    /// `data/enemies/haydut.ron`). `Ok(None)` when neither exists.
    pub fn load(game_dir: &Path, id: &str) -> Result<Option<Self>, DataError> {
        if let Some((src, path)) = read(game_dir, "encounters", id)? {
            return Self::from_ron_str(&src, &path, id).map(Some);
        }
        if crate::vfs::is_file(
            &game_dir
                .join("data")
                .join("enemies")
                .join(format!("{id}.ron")),
        ) {
            return Ok(Some(Self {
                id: id.to_string(),
                enemies: vec![id.to_string()],
                ..Self::default()
            }));
        }
        Ok(None)
    }
}

/// A character's own shot in the attack phase (COMBAT.md §2), set in
/// `data/characters/<id>.ron` as `shot: (...)`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct ShotDef {
    /// Seconds between shots while Z is held.
    pub every: f32,
    /// Bullets per shot, fanned out over `spread_deg`.
    pub count: u32,
    pub spread_deg: f32,
    /// Pixels per second, straight up.
    pub speed: f32,
    /// Damage multiplier on the character's attack.
    pub power: f32,
}

impl Default for ShotDef {
    fn default() -> Self {
        Self {
            every: 0.25,
            count: 1,
            spread_deg: 0.0,
            speed: 360.0,
            power: 1.0,
        }
    }
}

/// Shots a member fires on their own while someone else is controlled,
/// set in `data/characters/<id>.ron` as `auto_shot: (...)`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct AutoShotDef {
    /// Seconds between shots.
    pub every: f32,
    /// Damage multiplier on the character's attack.
    pub power: f32,
    /// Pixels per second.
    pub speed: f32,
}

impl Default for AutoShotDef {
    fn default() -> Self {
        Self {
            every: 0.9,
            power: 0.5,
            speed: 300.0,
        }
    }
}

/// Battle tuning for the whole game: `battle: (...)` in `game.ron`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct BattleSettings {
    /// The player's soul, pixels per second.
    pub soul_speed: f32,
    /// The player's soul hit radius (smaller than it looks feels fair).
    pub soul_radius: f32,
    /// Seconds without damage after a hit.
    pub invulnerable: f32,
    /// Seconds between member switches.
    pub switch_cooldown: f32,
    /// Seconds of the intro before the first attack phase.
    pub intro: f32,
    /// A bullet passing this many pixels outside the hit radius counts
    /// as a graze (a near miss).
    pub graze_range: f32,
    /// Sound effects (`assets/audio/sfx/<id>`): on taking damage and on a
    /// graze. Empty → silent.
    pub hit_sfx: String,
    pub graze_sfx: String,
    /// When a party shot hits an enemy soul, when an enemy goes down,
    /// when the battle is won, and when the whole party is down.
    pub foe_hit_sfx: String,
    pub foe_down_sfx: String,
    pub win_sfx: String,
    pub lose_sfx: String,
}

impl Default for BattleSettings {
    fn default() -> Self {
        Self {
            soul_speed: 150.0,
            soul_radius: 4.0,
            invulnerable: 1.0,
            switch_cooldown: 0.3,
            intro: 1.2,
            graze_range: 12.0,
            hit_sfx: String::new(),
            graze_sfx: String::new(),
            foe_hit_sfx: String::new(),
            foe_down_sfx: String::new(),
            win_sfx: String::new(),
            lose_sfx: String::new(),
        }
    }
}

/// Damage of one hit: attack minus defense, at least 1.
pub fn damage(attack: f32, defense: i32) -> i32 {
    ((attack.round() as i32) - defense).max(1)
}

/// IMPLICIT_SOME lets optional fields skip `Some(...)`, as in game.ron.
pub(crate) fn parse<T: DeserializeOwned>(src: &str, path: &Path) -> Result<T, DataError> {
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(src)
        .map_err(|e| DataError::from_ron(path, e))
}

/// Reads `data/<folder>/<id>.ron`; `Ok(None)` when it does not exist.
fn read(
    game_dir: &Path,
    folder: &str,
    id: &str,
) -> Result<Option<(String, std::path::PathBuf)>, DataError> {
    let path = game_dir.join("data").join(folder).join(format!("{id}.ron"));
    match crate::vfs::read_to_string(&path) {
        Ok(src) => Ok(Some((src, path))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(DataError::Io { path, source }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> &'static Path {
        Path::new("x.ron")
    }

    #[test]
    fn enemy_defaults_and_names() {
        let e = EnemyDef::from_ron_str("(hp: 50)", p(), "haydut").unwrap();
        assert_eq!(e.hp, 50);
        assert_eq!(e.name_key, "enemy_haydut");
        assert_eq!(e.sprite, "haydut");
        assert_eq!(EnemyDef::fallback("kurt").name_key, "enemy_kurt");
        assert_eq!(e.soul.behavior, SoulBehavior::Flee);
        let e = EnemyDef::from_ron_str(
            "(soul: (behavior: Chase, speed: 40, color: (1, 2, 3)))",
            p(),
            "kurt",
        )
        .unwrap();
        assert_eq!(e.soul.behavior, SoulBehavior::Chase);
        assert_eq!((e.soul.speed, e.soul.radius), (40.0, 7.0));
        assert_eq!(e.soul.color, Some((1, 2, 3)));
        assert_eq!((e.soul.flee_range, e.soul.wander_time), (90.0, 2.0));
    }

    #[test]
    fn pattern_parses() {
        let src = "(duration: 4.0, emitters: [
            (at: Top, every: 0.3, count: 3, spread_deg: 30, speed: 100, bullet: \"yaprak\", aim: Inward),
            (aim: Angle(45)),
        ])";
        let pat = PatternDef::from_ron_str(src, p(), "yagmur").unwrap();
        assert_eq!(pat.duration, 4.0);
        assert_eq!(pat.emitters[0].at, EmitFrom::Top);
        assert_eq!(pat.emitters[0].aim, Aim::Inward);
        assert_eq!(pat.emitters[1].aim, Aim::Angle(45.0));
        assert_eq!(pat.emitters[1].count, 1);
    }

    #[test]
    fn pattern_errors_have_positions() {
        let err =
            PatternDef::from_ron_str("(\n  emitters: [(aim: Sideways)],\n)", p(), "x").unwrap_err();
        assert!(err.to_string().starts_with("x.ron:2:"), "{err}");
    }

    #[test]
    fn encounter_defaults() {
        let e = EncounterDef::from_ron_str("(enemies: [\"a\", \"b\"])", p(), "iki").unwrap();
        assert_eq!(e.enemies, ["a", "b"]);
        assert_eq!(e.attack_time, 6.0);
        assert!(e.music.is_empty());
    }

    #[test]
    fn encounter_falls_back_to_an_enemy_with_the_same_id() {
        let dir = std::env::temp_dir().join(format!("deltaslop-enc-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("data/enemies")).unwrap();
        std::fs::write(dir.join("data/enemies/kurt.ron"), "()").unwrap();
        let e = EncounterDef::load(&dir, "kurt").unwrap().unwrap();
        assert_eq!(e.enemies, ["kurt"]);
        assert!(EncounterDef::load(&dir, "yok").unwrap().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn damage_is_at_least_one() {
        assert_eq!(damage(8.0, 2), 6);
        assert_eq!(damage(2.0, 5), 1);
        assert_eq!(damage(4.6, 0), 5);
    }
}
