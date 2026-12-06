//! Serde data types for a game folder (`games/<game>/`).
//!
//! This crate must not depend on macroquad so it can be tested without a window.

pub mod error;
pub mod game_config;

pub use error::DataError;
pub use game_config::GameConfig;
