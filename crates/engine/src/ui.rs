//! Shared drawing helpers for boxes, lists and text, used by the dialogue
//! box, the menus and the title screen.

use std::path::Path;

use data::{split_money, Currency};
use macroquad::prelude::*;

pub const FONT_SIZE: u16 = 18;
pub const LINE_H: f32 = 24.0;
pub const PAD: f32 = 12.0;
pub const DIM: Color = Color::new(0.55, 0.55, 0.6, 1.0);

/// Draws text with the game's font. Cheap to clone: macroquad's `Font` is
/// a shared handle to one texture atlas.
#[derive(Clone)]
pub struct Painter {
    font: Option<Font>,
}

impl Painter {
    pub fn new(font: Option<Font>) -> Self {
        Self { font }
    }

    pub fn font(&self) -> Option<&Font> {
        self.font.as_ref()
    }

    /// `y` is the text baseline.
    pub fn text(&self, s: &str, x: f32, y: f32, color: Color) {
        draw_text_ex(
            s,
            x.round(),
            y.round(),
            TextParams {
                font: self.font.as_ref(),
                font_size: FONT_SIZE,
                color,
                ..Default::default()
            },
        );
    }

    pub fn width(&self, s: &str) -> f32 {
        measure_text(s, self.font.as_ref(), FONT_SIZE, 1.0).width
    }

    /// A vertical list in a panel; `selected` gets the cursor. Entries with
    /// `false` are drawn dimmed (not available right now).
    pub fn list(&self, r: Rect, entries: &[(String, bool)], selected: Option<usize>) {
        draw_panel(r);
        for (i, (label, enabled)) in entries.iter().enumerate() {
            let y = r.y + PAD + FONT_SIZE as f32 - 2.0 + i as f32 * LINE_H;
            let is_sel = selected == Some(i);
            if is_sel {
                draw_cursor(r.x + PAD, y - 6.0);
            }
            let color = match (*enabled, is_sel) {
                (false, _) => DIM,
                (true, true) => YELLOW,
                (true, false) => WHITE,
            };
            self.text(label, r.x + PAD + 16.0, y, color);
        }
    }

    /// Height of a [`Painter::list`] panel with `n` entries.
    pub fn list_height(n: usize) -> f32 {
        n as f32 * LINE_H + 2.0 * PAD - 4.0
    }
}

pub fn draw_panel(r: Rect) {
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.05, 0.05, 0.08, 0.97));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, WHITE);
}

/// Small right-pointing triangle, vertically centered on `cy`.
pub fn draw_cursor(x: f32, cy: f32) {
    draw_triangle(
        vec2(x, cy - 5.0),
        vec2(x, cy + 5.0),
        vec2(x + 7.0, cy),
        YELLOW,
    );
}

/// Moves a list selection with Up/Down, wrapping around.
pub fn step_selection(selected: &mut usize, len: usize, up: bool, down: bool) {
    if len == 0 {
        return;
    }
    if up {
        *selected = (*selected + len - 1) % len;
    }
    if down {
        *selected = (*selected + 1) % len;
    }
}

/// `1234` → `12 altın 3 gümüş 4 bakır`, or the plain number without units.
pub fn format_money(wallet: u64, currency: &[Currency]) -> String {
    let parts = split_money(wallet, currency);
    if parts.is_empty() {
        return wallet.to_string();
    }
    parts
        .iter()
        .map(|(id, n)| format!("{n} {id}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Seconds → `h:mm:ss`.
pub fn format_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Until translations (M5): an id with its first letter capitalized and
/// `_` shown as a space.
pub fn display_name(id: &str) -> String {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) => first
            .to_uppercase()
            .chain(chars)
            .map(|c| if c == '_' { ' ' } else { c })
            .collect(),
        None => String::new(),
    }
}

/// Engine UI text. M5 moves these to `lang/<locale>/ui.ron`; until then
/// Turkish locales get Turkish and everything else English.
pub fn ui_text(lang: &str, key: &str) -> &'static str {
    const TABLE: &[(&str, &str, &str)] = &[
        ("new_game", "Yeni Oyun", "New Game"),
        ("continue", "Devam Et", "Continue"),
        ("load", "Yükle", "Load"),
        ("quit", "Çıkış", "Quit"),
        ("items", "Eşyalar", "Items"),
        ("save", "Kaydet", "Save"),
        ("to_title", "Başlığa Dön", "Back to Title"),
        ("no_items", "Hiç eşyan yok.", "You have no items."),
        ("money", "Para", "Money"),
        ("play_time", "Süre", "Time"),
        ("slot", "Dosya", "File"),
        ("autosave", "Otomatik", "Autosave"),
        ("empty", "Boş", "Empty"),
        ("unreadable", "Okunamıyor", "Unreadable"),
        ("saved", "Kaydedildi.", "Saved."),
        ("save_failed", "Kaydedilemedi.", "Could not save."),
        ("load_failed", "Yüklenemedi.", "Could not load."),
        ("overwrite", "Üzerine yazılsın mı?", "Overwrite?"),
        (
            "title_confirm",
            "Kaydedilmemiş ilerleme kaybolacak. Emin misin?",
            "Unsaved progress will be lost. Are you sure?",
        ),
        ("yes", "Evet", "Yes"),
        ("no", "Hayır", "No"),
        (
            "save_disabled",
            "Şu an kayıt yapılamaz.",
            "You cannot save right now.",
        ),
        (
            "save_points_only",
            "Yalnızca kayıt noktalarında kaydedebilirsin.",
            "You can only save at save points.",
        ),
        (
            "save_not_here",
            "Burada kayıt yapılamaz.",
            "You cannot save here.",
        ),
    ];
    let turkish = lang.starts_with("tr");
    TABLE
        .iter()
        .find(|(k, _, _)| *k == key)
        .map_or("???", |(_, tr, en)| if turkish { tr } else { en })
}

/// Loads `assets/fonts/<name>`. Missing or broken → `None` (built-in font,
/// ASCII only) and a warning.
pub fn load_font(game_dir: &Path, name: &str) -> Option<Font> {
    if name.is_empty() {
        log::warn!(
            "game.ron: 'font' yok; yerleşik font yalnızca ASCII çizer (Türkçe karakterler bozuk görünür) / \
             no font set; the built-in font is ASCII only"
        );
        return None;
    }
    let path = game_dir.join("assets").join("fonts").join(name);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            log::warn!(
                "{}: font okunamadı / could not read font: {e}",
                path.display()
            );
            return None;
        }
    };
    match load_ttf_font_from_bytes(&bytes) {
        Ok(font) => Some(font),
        Err(e) => {
            log::warn!(
                "{}: font yüklenemedi / could not load font: {e}",
                path.display()
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_money_and_time() {
        assert_eq!(display_name("ada"), "Ada");
        assert_eq!(display_name("çınar"), "Çınar");
        assert_eq!(display_name("eski_anahtar"), "Eski anahtar");
        assert_eq!(display_name(""), "");
        let units = [Currency {
            id: "altın".into(),
            value: 1,
        }];
        assert_eq!(format_money(250, &units), "250 altın");
        assert_eq!(format_money(250, &[]), "250");
        assert_eq!(format_time(3725.9), "1:02:05");
    }

    #[test]
    fn selection_wraps() {
        let mut s = 0;
        step_selection(&mut s, 3, true, false);
        assert_eq!(s, 2);
        step_selection(&mut s, 3, false, true);
        assert_eq!(s, 0);
        step_selection(&mut s, 0, true, true);
        assert_eq!(s, 0);
    }

    #[test]
    fn every_ui_key_has_text() {
        assert_eq!(ui_text("tr-tr", "save"), "Kaydet");
        assert_eq!(ui_text("en-us", "save"), "Save");
        assert_eq!(ui_text("en-us", "nope"), "???");
    }
}
