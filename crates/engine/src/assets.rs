//! Texture loading with a cache. Missing or broken images never crash the
//! game: the caller gets `None`, a warning is logged once, and the renderer
//! draws the pink/black "missing texture" pattern instead.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use macroquad::prelude::*;

#[derive(Default)]
pub struct TextureCache {
    // `None` remembers a failed load so we warn only once per file.
    textures: HashMap<PathBuf, Option<Texture2D>>,
}

impl TextureCache {
    /// Loads a texture synchronously (pixel-art filtering), or returns the
    /// cached result.
    pub fn get(&mut self, path: &Path) -> Option<Texture2D> {
        self.textures
            .entry(path.to_path_buf())
            .or_insert_with(|| load(path))
            .clone()
    }

    /// Forget everything; used by hot reload.
    pub fn clear(&mut self) {
        self.textures.clear();
    }
}

fn load(path: &Path) -> Option<Texture2D> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            log::warn!(
                "{}: görsel okunamadı / could not read image: {e}",
                path.display()
            );
            return None;
        }
    };
    match Image::from_file_with_format(&bytes, None) {
        Ok(image) => {
            let tex = Texture2D::from_image(&image);
            tex.set_filter(FilterMode::Nearest);
            Some(tex)
        }
        Err(e) => {
            log::warn!(
                "{}: görsel çözülemedi / could not decode image: {e}",
                path.display()
            );
            None
        }
    }
}

/// Pink/black checkerboard used wherever a texture is missing.
pub fn draw_missing(x: f32, y: f32, w: f32, h: f32) {
    let (hw, hh) = (w / 2.0, h / 2.0);
    draw_rectangle(x, y, w, h, MAGENTA);
    draw_rectangle(x, y, hw, hh, BLACK);
    draw_rectangle(x + hw, y + hh, hw, hh, BLACK);
}
