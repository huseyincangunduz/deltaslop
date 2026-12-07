//! Serde data types for a game folder (`games/<game>/`).
//!
//! This crate must not depend on macroquad so it can be tested without a window.

pub mod battle;
pub mod character;
pub mod dir;
pub mod error;
pub mod game_config;
pub mod lang;
pub mod room;
pub mod save;
pub mod sprite;
pub mod state;
pub mod tiled;
pub mod vfs;

pub use battle::{
    Aim, AutoShotDef, BattleSettings, EmitFrom, Emitter, EncounterDef, EnemyDef, EnemySoulDef,
    PatternDef, ShotDef, SoulBehavior,
};
pub use character::CharacterDef;
pub use dir::Dir;
pub use error::DataError;
pub use game_config::{split_money, Currency, GameConfig};
pub use lang::Settings;
pub use room::{ObjectKind, Room, RoomObject};
pub use save::{SaveError, SaveFile, SaveStore, Slot, SlotStatus};
pub use state::{GameState, MemberState, SavePolicy, Value};
