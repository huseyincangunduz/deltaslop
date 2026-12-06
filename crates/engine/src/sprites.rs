//! Sprite maps loaded from `assets/sprites/`, with a cache.
//!
//! A missing `.sprite.ron` → the character is drawn as a placeholder box.
//! A missing `.sprite.png` → frames are drawn as the pink/black pattern.
//! Neither crashes the game; each problem is logged once.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use data::sprite::{sprite_paths, SpriteSheet};
use data::Dir;
use macroquad::prelude::*;

use crate::assets::{draw_missing, TextureCache};

pub struct Sprite {
    pub sheet: SpriteSheet,
    pub texture: Option<Texture2D>,
}

pub struct SpriteCache {
    dir: PathBuf,
    // `None` remembers a failed load so we warn only once.
    sprites: HashMap<String, Option<Sprite>>,
}

impl SpriteCache {
    pub fn new(game_dir: &Path) -> Self {
        Self {
            dir: game_dir.join("assets").join("sprites"),
            sprites: HashMap::new(),
        }
    }

    /// Loads `<name>.sprite.ron/png`. If the exact name is missing and it
    /// looks like `<base>-<outfit>`, tries `<base>-default` before giving up.
    pub fn get(&mut self, name: &str, textures: &mut TextureCache) -> Option<&Sprite> {
        if !self.sprites.contains_key(name) {
            let loaded = self.load(name, textures).or_else(|| {
                let (base, outfit) = name.rsplit_once('-')?;
                if outfit == "default" {
                    return None;
                }
                let fallback = format!("{base}-default");
                log::warn!(
                    "sprite '{name}' yok, '{fallback}' deneniyor / missing, trying default outfit"
                );
                self.load(&fallback, textures)
            });
            self.sprites.insert(name.to_string(), loaded);
        }
        self.sprites.get(name).and_then(Option::as_ref)
    }

    fn load(&self, name: &str, textures: &mut TextureCache) -> Option<Sprite> {
        let (png, ron) = sprite_paths(&self.dir, name);
        match SpriteSheet::load(&ron) {
            Ok(sheet) => Some(Sprite {
                sheet,
                texture: textures.get(&png),
            }),
            Err(e) => {
                log::warn!("{e}");
                None
            }
        }
    }

    /// A sprite already loaded with [`SpriteCache::get`]; does not load.
    pub fn loaded(&self, name: &str) -> Option<&Sprite> {
        self.sprites.get(name).and_then(Option::as_ref)
    }

    pub fn clear(&mut self) {
        self.sprites.clear();
    }
}

/// Draws a character standing on the tile whose top-left corner is at
/// `(x, y)`: feet on the bottom edge of the tile, centered horizontally.
pub fn draw_character(
    sprite: Option<&Sprite>,
    walking: bool,
    facing: Dir,
    time: f32,
    x: f32,
    y: f32,
    tile: f32,
) {
    let Some(sprite) = sprite else {
        return draw_placeholder(facing, x, y, tile);
    };
    let Some(anim) = sprite.sheet.character_animation(walking, facing) else {
        return draw_placeholder(facing, x, y, tile);
    };
    let (fw, fh) = (
        sprite.sheet.frame_size.0 as f32,
        sprite.sheet.frame_size.1 as f32,
    );
    let dx = (x + (tile - fw) / 2.0).round();
    let dy = y + tile - fh;
    match &sprite.texture {
        Some(tex) => {
            let (col, row) = anim.frame_at(time);
            draw_texture_ex(
                tex,
                dx,
                dy,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(col as f32 * fw, row as f32 * fh, fw, fh)),
                    ..Default::default()
                },
            );
        }
        None => draw_missing(dx, dy, fw, fh),
    }
}

/// A box with a mark on the facing side, for characters without a sprite.
fn draw_placeholder(facing: Dir, x: f32, y: f32, tile: f32) {
    let pad = tile / 8.0;
    draw_rectangle(x + pad, y + pad, tile - 2.0 * pad, tile - 2.0 * pad, WHITE);
    let mark = tile / 4.0;
    let (mx, my) = match facing {
        Dir::Up => (x + (tile - mark) / 2.0, y + pad),
        Dir::Down => (x + (tile - mark) / 2.0, y + tile - pad - mark),
        Dir::Left => (x + pad, y + (tile - mark) / 2.0),
        Dir::Right => (x + tile - pad - mark, y + (tile - mark) / 2.0),
    };
    draw_rectangle(mx, my, mark, mark, DARKBLUE);
}
