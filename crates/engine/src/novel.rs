//! `Novel` mode (DESIGN.md §2.1): a full-screen scene with a background
//! and full-body characters, opened by a script's `novel:` block. The
//! dialogue box keeps working on top of it, so the same script lines run
//! here and in the world.
//!
//! Files: `assets/backgrounds/<name>.png` and
//! `assets/fullbody/<who>/<emotion>.png` (falls back to `neutral.png`),
//! both with per-language versions like other images. A missing
//! background leaves the screen black; a missing figure is skipped.

use std::path::{Path, PathBuf};

use macroquad::prelude::*;

use crate::assets::TextureCache;
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};

/// Figures stand on the bottom edge (the dialogue box covers their legs,
/// as in most visual novels) and are at most this tall.
const FIGURE_BOTTOM: f32 = VIRTUAL_HEIGHT as f32;
const FIGURE_MAX_H: f32 = VIRTUAL_HEIGHT as f32 * 0.9;

pub struct NovelScene {
    backgrounds_dir: PathBuf,
    fullbody_dir: PathBuf,
    textures: TextureCache,
    /// Inside a `novel:` block: the world is hidden.
    active: bool,
    bg: Option<String>,
    /// `(who, emotion)` in the order they were first shown; this is also
    /// their left-to-right order on screen.
    figures: Vec<(String, String)>,
}

impl NovelScene {
    pub fn new(game_dir: &Path) -> Self {
        let assets = game_dir.join("assets");
        Self {
            backgrounds_dir: assets.join("backgrounds"),
            fullbody_dir: assets.join("fullbody"),
            textures: TextureCache::default(),
            active: false,
            bg: None,
            figures: Vec::new(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn begin(&mut self) {
        self.active = true;
        self.bg = None;
    }

    /// The `novel:` block ended: back to the world, figures go too.
    pub fn end(&mut self) {
        self.active = false;
        self.bg = None;
        self.figures.clear();
    }

    pub fn set_bg(&mut self, name: &str) {
        if !self.active {
            log::warn!(
                "bg {name}: yalnızca novel: bloğu içinde görünür / only visible inside a novel: block"
            );
        }
        self.bg = Some(name.to_string());
    }

    /// Shows `who`, or changes the emotion of one already shown (it keeps
    /// its place).
    pub fn show(&mut self, who: &str, emotion: &str) {
        match self.figures.iter_mut().find(|(w, _)| w == who) {
            Some(f) => f.1 = emotion.to_string(),
            None => self.figures.push((who.to_string(), emotion.to_string())),
        }
    }

    pub fn hide(&mut self, who: &str) {
        self.figures.retain(|(w, _)| w != who);
    }

    /// A main script ended. Full-body images shown outside a `novel:` block
    /// (`show x fullbody`) last until then, like portraits.
    pub fn script_finished(&mut self) {
        if !self.active {
            self.figures.clear();
        }
    }

    pub fn set_locales(&mut self, locales: Vec<String>) {
        self.textures.set_locales(locales);
    }

    /// F5.
    pub fn clear_cache(&mut self) {
        self.textures.clear();
    }

    pub fn draw(&mut self) {
        let (w, h) = (VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32);
        if self.active {
            draw_rectangle(0.0, 0.0, w, h, BLACK);
            let bg = self.bg.clone();
            if let Some(tex) = bg.and_then(|name| {
                let path = self.backgrounds_dir.join(format!("{name}.png"));
                self.textures.get(&path)
            }) {
                draw_cover(&tex, w, h);
            }
        }

        let n = self.figures.len();
        // Cloned so the texture cache (`&mut self`) can be used in the loop.
        for (i, (who, emotion)) in self.figures.clone().iter().enumerate() {
            let Some(tex) = self.figure(who, emotion) else {
                continue;
            };
            // Evenly spaced: one figure in the middle, two at 1/3 and 2/3...
            let cx = w * (i + 1) as f32 / (n + 1) as f32;
            let scale = (FIGURE_MAX_H / tex.height()).min(w / (n as f32 * tex.width()));
            let (dw, dh) = (tex.width() * scale, tex.height() * scale);
            draw_texture_ex(
                &tex,
                (cx - dw / 2.0).round(),
                (FIGURE_BOTTOM - dh).round(),
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(dw, dh)),
                    ..Default::default()
                },
            );
        }
    }

    fn figure(&mut self, who: &str, emotion: &str) -> Option<Texture2D> {
        let dir = self.fullbody_dir.join(who);
        let wanted = dir.join(format!("{emotion}.png"));
        if self.textures.exists(&wanted) {
            return self.textures.get(&wanted);
        }
        // Fall back to neutral (DESIGN.md §5.3); warns once if that is missing too.
        self.textures.get(&dir.join("neutral.png"))
    }
}

/// Scales a texture to cover the whole `w`×`h` screen, keeping its shape
/// and centring it (edges may be cut off).
pub(crate) fn draw_cover(tex: &Texture2D, w: f32, h: f32) {
    let scale = (w / tex.width()).max(h / tex.height());
    let (dw, dh) = (tex.width() * scale, tex.height() * scale);
    draw_texture_ex(
        tex,
        ((w - dw) / 2.0).round(),
        ((h - dh) / 2.0).round(),
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(dw, dh)),
            ..Default::default()
        },
    );
}
