//! Dialogue box, portraits and choice menu (`Dialogue` mode, DESIGN.md §2.1).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use macroquad::prelude::*;
use story::{Reply, ThreadId};

use crate::assets::TextureCache;
use crate::input::{Action, InputState};
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::text::{layout, Layout, Typewriter};
use crate::ui::{draw_panel, Painter, PAD};

const MARGIN: f32 = 16.0;
const PORTRAIT: f32 = 96.0;
const MAX_LINES: usize = 4;

/// The dialogue box: tall enough for `MAX_LINES` lines and the portrait,
/// so it grows with `line_height` in game.ron.
fn box_rect(line_h: f32) -> Rect {
    let h = (MAX_LINES as f32 * line_h + 2.0 * PAD + 4.0).max(PORTRAIT + 2.0 * PAD + 4.0);
    Rect::new(
        MARGIN,
        VIRTUAL_HEIGHT as f32 - MARGIN - h,
        VIRTUAL_WIDTH as f32 - 2.0 * MARGIN,
        h,
    )
}

struct Said {
    thread: ThreadId,
    name: Option<String>,
    /// `(who, emotion)` of the portrait to show, if any.
    portrait: Option<(String, String)>,
    layout: Layout,
    typewriter: Typewriter,
}

struct Menu {
    thread: ThreadId,
    choices: Vec<String>,
    selected: usize,
}

pub struct DialogueBox {
    portraits_dir: PathBuf,
    textures: TextureCache,
    painter: Painter,
    text_speed: f32,
    said: Option<Said>,
    /// The line was answered; hide it unless another line or a menu comes
    /// this frame (avoids flicker between consecutive lines).
    stale: bool,
    menu: Option<Menu>,
    /// who → emotion, set by `show`, cleared by `hide` and at script end.
    portraits: HashMap<String, String>,
    time: f32,
}

impl DialogueBox {
    pub fn new(game_dir: &Path, painter: Painter, text_speed: f32) -> Self {
        Self {
            portraits_dir: game_dir.join("assets").join("portraits"),
            textures: TextureCache::default(),
            painter,
            text_speed,
            said: None,
            stale: false,
            menu: None,
            portraits: HashMap::new(),
            time: 0.0,
        }
    }

    /// Whether the box takes input and blocks the world.
    pub fn is_active(&self) -> bool {
        self.menu.is_some() || (self.said.is_some() && !self.stale)
    }

    /// Language changed: portraits may have per-language versions.
    pub fn set_locales(&mut self, locales: Vec<String>) {
        self.textures.set_locales(locales);
    }

    pub fn show_portrait(&mut self, who: &str, emotion: &str) {
        self.portraits.insert(who.to_string(), emotion.to_string());
    }

    pub fn hide_portrait(&mut self, who: &str) {
        self.portraits.remove(who);
    }

    /// `name` is the speaker's display name; `None` for narrator and signs.
    pub fn say(&mut self, thread: ThreadId, speaker: &str, name: Option<String>, text: &str) {
        let portrait = self
            .portraits
            .get(speaker)
            .map(|e| (speaker.to_string(), e.clone()));
        let text_x = if portrait.is_some() {
            PORTRAIT + PAD
        } else {
            0.0
        };
        let width = box_rect(self.painter.line_h()).w - 2.0 * PAD - text_x;
        let (font, size) = (self.painter.font(), self.painter.size());
        let advance = |c: char| measure_text(c.encode_utf8(&mut [0; 4]), font, size, 1.0).width;
        let layout = layout(text, width, &advance);
        if layout.lines > MAX_LINES {
            log::warn!(
                "metin {} satır, kutuya {MAX_LINES} sığar; bölün / text has {} lines, the box fits {MAX_LINES}: \"{text}\"",
                layout.lines,
                layout.lines
            );
        }
        let typewriter = Typewriter::new(&layout, self.text_speed);
        self.said = Some(Said {
            thread,
            name,
            portrait,
            layout,
            typewriter,
        });
        self.stale = false;
    }

    pub fn menu(&mut self, thread: ThreadId, choices: Vec<String>) {
        self.menu = Some(Menu {
            thread,
            choices,
            selected: 0,
        });
        // Keep the question that led to the menu on screen.
        self.stale = false;
        if let Some(s) = &mut self.said {
            s.typewriter.finish();
        }
    }

    /// The main script ended.
    pub fn close(&mut self) {
        self.said = None;
        self.menu = None;
        self.portraits.clear();
        self.stale = false;
    }

    /// Call after this frame's script commands are handled.
    pub fn end_frame(&mut self) {
        if self.stale {
            self.said = None;
            self.stale = false;
        }
    }

    /// Handles input. Returns the answer for a waiting script, if any.
    pub fn update(&mut self, input: &InputState, dt: f32) -> Option<(ThreadId, Reply)> {
        self.time += dt;
        if let Some(menu) = &mut self.menu {
            let n = menu.choices.len();
            if input.pressed(Action::Up) {
                menu.selected = (menu.selected + n - 1) % n;
            }
            if input.pressed(Action::Down) {
                menu.selected = (menu.selected + 1) % n;
            }
            if input.pressed(Action::Confirm) {
                let reply = (menu.thread, Reply::Choice(menu.selected));
                self.menu = None;
                self.stale = true;
                return Some(reply);
            }
            return None;
        }
        let said = self.said.as_mut().filter(|_| !self.stale)?;
        said.typewriter.update(dt);
        if input.pressed(Action::Confirm) {
            if !said.typewriter.done() {
                said.typewriter.finish();
            } else {
                self.stale = true;
                return Some((said.thread, Reply::Done));
            }
        }
        None
    }

    pub fn draw(&mut self) {
        // Load the portrait first: that needs `&mut self` (texture cache),
        // which can't overlap with borrowing `self.said` below.
        let portrait = self.said.as_ref().and_then(|s| s.portrait.clone());
        let portrait_tex = portrait.and_then(|(who, emotion)| self.portrait(&who, &emotion));

        if let Some(said) = &self.said {
            let r = box_rect(self.painter.line_h());
            draw_panel(r);
            let mut text_x = r.x + PAD;
            if said.portrait.is_some() {
                let (px, py) = (r.x + PAD, r.y + (r.h - PORTRAIT) / 2.0);
                if let Some(tex) = &portrait_tex {
                    draw_fitted(tex, px, py, PORTRAIT);
                }
                text_x += PORTRAIT + PAD;
            }
            if let Some(name) = &said.name {
                self.draw_name_tag(name, r);
            }
            self.draw_glyphs(said, text_x, r.y + PAD);
            if said.typewriter.done() && self.menu.is_none() && (self.time * 2.0).fract() < 0.6 {
                let (x, y) = (r.x + r.w - PAD - 10.0, r.y + r.h - PAD - 6.0);
                draw_triangle(vec2(x, y), vec2(x + 10.0, y), vec2(x + 5.0, y + 6.0), WHITE);
            }
        }
        if let Some(menu) = &self.menu {
            self.draw_menu(menu);
        }
    }

    fn portrait(&mut self, who: &str, emotion: &str) -> Option<Texture2D> {
        let dir = self.portraits_dir.join(who);
        let wanted = dir.join(format!("{emotion}.png"));
        if self.textures.exists(&wanted) {
            return self.textures.get(&wanted);
        }
        // Fall back to neutral (DESIGN.md §5.3); warns once if that is missing too.
        self.textures.get(&dir.join("neutral.png"))
    }

    fn text(&self, s: &str, x: f32, y: f32, color: Color) {
        self.painter.text(s, x, y, color);
    }

    fn draw_glyphs(&self, said: &Said, x0: f32, y0: f32) {
        let mut buf = [0u8; 4];
        for (i, g) in said.layout.glyphs[..said.typewriter.visible()]
            .iter()
            .enumerate()
        {
            if g.line >= MAX_LINES {
                break;
            }
            let color = g
                .style
                .color
                .map_or(WHITE, |[r, gr, b]| Color::from_rgba(r, gr, b, 255));
            let (mut x, mut y) = (
                x0 + g.x,
                y0 + self.painter.size() as f32 + g.line as f32 * self.painter.line_h(),
            );
            if g.style.shake {
                x += (self.time * 31.0 + i as f32 * 1.7).sin() * 1.2;
                y += (self.time * 37.0 + i as f32 * 2.3).cos() * 1.2;
            }
            let s = g.ch.encode_utf8(&mut buf);
            self.text(s, x.round(), y.round(), color);
            if g.style.bold {
                // No bold font file: draw twice, one pixel apart.
                self.text(s, x.round() + 1.0, y.round(), color);
            }
        }
    }

    fn draw_name_tag(&self, name: &str, r: Rect) {
        let w = self.painter.width(name) + 2.0 * PAD;
        let h = self.painter.line_h() + 4.0;
        let tag = Rect::new(r.x, r.y - h - 2.0, w, h);
        draw_panel(tag);
        let baseline = tag.y + 2.0 + self.painter.size() as f32;
        self.text(name, tag.x + PAD, baseline, YELLOW);
    }

    fn draw_menu(&self, menu: &Menu) {
        let widest = menu
            .choices
            .iter()
            .map(|c| self.painter.width(c))
            .fold(0.0, f32::max);
        let w = widest + 2.0 * PAD + 16.0;
        let h = self.painter.list_height(menu.choices.len());
        let r = Rect::new(
            VIRTUAL_WIDTH as f32 - MARGIN - w,
            box_rect(self.painter.line_h()).y - 8.0 - h,
            w,
            h,
        );
        draw_panel(r);
        for (i, choice) in menu.choices.iter().enumerate() {
            let y = self.painter.baseline(r.y, i);
            let selected = i == menu.selected;
            if selected {
                let (cx, cy) = (r.x + PAD, y - 10.0);
                draw_triangle(
                    vec2(cx, cy - 5.0),
                    vec2(cx, cy + 5.0),
                    vec2(cx + 7.0, cy),
                    YELLOW,
                );
            }
            self.text(
                choice,
                r.x + PAD + 16.0,
                y,
                if selected { YELLOW } else { WHITE },
            );
        }
    }
}

/// Draws a texture scaled to fit a `size`×`size` square, keeping its shape.
fn draw_fitted(tex: &Texture2D, x: f32, y: f32, size: f32) {
    let (w, h) = (tex.width(), tex.height());
    let scale = (size / w).min(size / h);
    let (dw, dh) = (w * scale, h * scale);
    draw_texture_ex(
        tex,
        (x + (size - dw) / 2.0).round(),
        (y + (size - dh) / 2.0).round(),
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(dw, dh)),
            ..Default::default()
        },
    );
}
