//! Sprite maps (DESIGN.md §5.2): `<name>.sprite.png` + `<name>.sprite.ron`.
//!
//! ```ron
//! (
//!     frame_size: (32, 48),
//!     animations: {
//!         "idle_down": (row: 0, frames: [0], fps: 0),
//!         "walk_down": (row: 0, frames: [1, 0, 2, 0], fps: 8),
//!     },
//! )
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{DataError, Dir};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Animation {
    /// Row in the sheet.
    pub row: u32,
    /// Column of each frame, in play order.
    pub frames: Vec<u32>,
    /// Frames per second; 0 shows the first frame only.
    #[serde(default)]
    pub fps: f32,
}

impl Animation {
    /// `(column, row)` of the frame shown `time` seconds into the animation.
    pub fn frame_at(&self, time: f32) -> (u32, u32) {
        let col = if self.frames.is_empty() {
            0
        } else if self.fps <= 0.0 {
            self.frames[0]
        } else {
            let i = (time.max(0.0) * self.fps) as usize % self.frames.len();
            self.frames[i]
        };
        (col, self.row)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SpriteSheet {
    /// Size of one frame in pixels.
    pub frame_size: (u32, u32),
    pub animations: HashMap<String, Animation>,
}

/// Paths of a sprite's image and description: `<dir>/<name>.sprite.png|ron`.
pub fn sprite_paths(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    (
        dir.join(format!("{name}.sprite.png")),
        dir.join(format!("{name}.sprite.ron")),
    )
}

impl SpriteSheet {
    pub fn from_ron_str(src: &str, path: &Path) -> Result<Self, DataError> {
        ron::from_str(src).map_err(|e| DataError::from_ron(path, e))
    }

    pub fn load(path: &Path) -> Result<Self, DataError> {
        let src = crate::vfs::read_to_string(path).map_err(|source| DataError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_ron_str(&src, path)
    }

    /// Animation for a character: `walk_<dir>` while walking, else `idle_<dir>`.
    ///
    /// Falls back so a sheet with fewer animations still shows something:
    /// `walk_<dir>` → `idle_<dir>` → `idle_down` → any animation.
    pub fn character_animation(&self, walking: bool, facing: Dir) -> Option<&Animation> {
        let dir = match facing {
            Dir::Up => "up",
            Dir::Down => "down",
            Dir::Left => "left",
            Dir::Right => "right",
        };
        let walk = format!("walk_{dir}");
        let idle = format!("idle_{dir}");
        let wanted = walking
            .then(|| self.animations.get(&walk))
            .flatten()
            .or_else(|| self.animations.get(&idle))
            .or_else(|| self.animations.get("idle_down"));
        // Last resort: alphabetically first, so the choice is stable.
        wanted.or_else(|| {
            self.animations
                .iter()
                .min_by(|a, b| a.0.cmp(b.0))
                .map(|(_, a)| a)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: &str = r#"(
        frame_size: (32, 48),
        animations: {
            "idle_down":  (row: 0, frames: [0], fps: 0),
            "walk_down":  (row: 0, frames: [1, 0, 2, 0], fps: 8),
            "idle_left":  (row: 1, frames: [0]),
        },
    )"#;

    fn sheet() -> SpriteSheet {
        SpriteSheet::from_ron_str(SHEET, Path::new("a.sprite.ron")).unwrap()
    }

    #[test]
    fn parses() {
        let s = sheet();
        assert_eq!(s.frame_size, (32, 48));
        assert_eq!(s.animations.len(), 3);
        assert_eq!(s.animations["idle_left"].fps, 0.0);
    }

    #[test]
    fn frames_advance_and_loop() {
        let walk = &sheet().animations["walk_down"];
        assert_eq!(walk.frame_at(0.0), (1, 0));
        assert_eq!(walk.frame_at(0.125), (0, 0));
        assert_eq!(walk.frame_at(0.25), (2, 0));
        assert_eq!(walk.frame_at(0.5), (1, 0), "loops after 4 frames");
        let idle = &sheet().animations["idle_down"];
        assert_eq!(idle.frame_at(10.0), (0, 0));
    }

    #[test]
    fn animation_fallbacks() {
        let s = sheet();
        let pick = |walking, dir| s.character_animation(walking, dir).unwrap().row;
        assert_eq!(pick(true, Dir::Down), 0); // walk_down
        assert_eq!(pick(true, Dir::Left), 1); // no walk_left → idle_left
        assert_eq!(pick(false, Dir::Up), 0); // no idle_up → idle_down
        assert!(s.character_animation(true, Dir::Down).unwrap().fps > 0.0);
    }

    #[test]
    fn syntax_error_has_position() {
        let err =
            SpriteSheet::from_ron_str("(\n frame_size: (32 48),\n)", Path::new("x.sprite.ron"))
                .unwrap_err();
        assert!(err.to_string().starts_with("x.sprite.ron:2:"));
    }
}
