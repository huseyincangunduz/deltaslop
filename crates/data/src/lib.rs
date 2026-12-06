//! Serde data types for a game folder (`games/<game>/`).
//!
//! This crate must not depend on macroquad so it can be tested without a window.

pub mod dir;
pub mod error;
pub mod game_config;
pub mod room;
pub mod tiled;

pub use dir::Dir;
pub use error::DataError;
pub use game_config::GameConfig;
pub use room::{ObjectKind, Room, RoomObject};
