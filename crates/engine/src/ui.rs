//! Shared drawing helpers for boxes, lists and text, used by the dialogue
//! box, the menus and the title screen.

use std::path::Path;

use macroquad::prelude::*;

pub const PAD: f32 = 12.0;
pub const DIM: Color = Color::new(0.55, 0.55, 0.6, 1.0);

/// Draws text with the game's font. Cheap to clone: macroquad's `Font` is
/// a shared handle to one texture atlas.
#[derive(Clone)]
pub struct Painter {
    font: Option<Font>,
    size: u16,
    line_h: f32,
}

/// Font sizes that still leave room for a few lines on the 640x480 screen.
const SIZE_RANGE: std::ops::RangeInclusive<u16> = 6..=64;

impl Painter {
    /// `line_height: None` → `size + 6`. A line height smaller than the
    /// font is raised to the font size.
    pub fn new(font: Option<Font>, size: u16, line_height: Option<u16>) -> Self {
        let clamped = size.clamp(*SIZE_RANGE.start(), *SIZE_RANGE.end());
        if clamped != size {
            log::warn!(
                "game.ron: font_size {size} desteklenmiyor, {clamped} kullanılıyor (aralık {}–{}) / \
                 font_size {size} is not supported, using {clamped} (range {}–{})",
                SIZE_RANGE.start(),
                SIZE_RANGE.end(),
                SIZE_RANGE.start(),
                SIZE_RANGE.end()
            );
        }
        let line_h = match line_height {
            None => clamped + 6,
            Some(h) if h < clamped => {
                log::warn!(
                    "game.ron: line_height {h}, font_size {clamped}'dan küçük; {clamped} kullanılıyor / \
                     line_height {h} is smaller than font_size {clamped}; using {clamped}"
                );
                clamped
            }
            Some(h) => h,
        };
        Self {
            font,
            size: clamped,
            line_h: line_h as f32,
        }
    }

    /// Text size in pixels (`font_size` in game.ron).
    pub fn size(&self) -> u16 {
        self.size
    }

    /// Distance between text lines in pixels (`line_height` in game.ron).
    pub fn line_h(&self) -> f32 {
        self.line_h
    }

    /// Baseline of line `i` in a panel whose top edge is at `top`.
    pub fn baseline(&self, top: f32, i: usize) -> f32 {
        top + PAD + self.size as f32 - 2.0 + i as f32 * self.line_h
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
                font_size: self.size,
                color,
                ..Default::default()
            },
        );
    }

    pub fn width(&self, s: &str) -> f32 {
        measure_text(s, self.font.as_ref(), self.size, 1.0).width
    }

    /// A vertical list in a panel; `selected` gets the cursor. Entries with
    /// `false` are drawn dimmed (not available right now).
    pub fn list(&self, r: Rect, entries: &[(String, bool)], selected: Option<usize>) {
        draw_panel(r);
        for (i, (label, enabled)) in entries.iter().enumerate() {
            let y = self.baseline(r.y, i);
            let is_sel = selected == Some(i);
            if is_sel {
                self.cursor(r.x + PAD, y);
            }
            let color = match (*enabled, is_sel) {
                (false, _) => DIM,
                (true, true) => YELLOW,
                (true, false) => WHITE,
            };
            self.text(label, r.x + PAD + self.indent(), y, color);
        }
    }

    /// Half the height of the selection cursor; grows with the font.
    fn cursor_half(&self) -> f32 {
        (self.size as f32 * 0.28).max(4.0).round()
    }

    /// The yellow selection cursor at `x`, for a line whose baseline is
    /// `baseline`. Centred on the letters (capitals are about 0.7 of the
    /// font size tall, so their middle is 0.35 above the baseline).
    pub fn cursor(&self, x: f32, baseline: f32) {
        let cy = (baseline - self.size as f32 * 0.35).round();
        let half = self.cursor_half();
        draw_triangle(
            vec2(x, cy - half),
            vec2(x, cy + half),
            vec2(x + half * 1.4, cy),
            YELLOW,
        );
    }

    /// Room for the cursor before a list entry's text.
    pub fn indent(&self) -> f32 {
        (self.cursor_half() * 1.4 + 8.0).max(16.0).round()
    }

    /// Height of a [`Painter::list`] panel with `n` entries.
    pub fn list_height(&self, n: usize) -> f32 {
        n as f32 * self.line_h + 2.0 * PAD - 4.0
    }
}

pub fn draw_panel(r: Rect) {
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.05, 0.05, 0.08, 0.97));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, WHITE);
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

/// Built-in UI text, used when the game's `lang/<locale>/ui.ron` does not
/// have the key (see `lang::Texts::ui`). Turkish locales get Turkish,
/// everything else English.
pub fn builtin_ui_text(lang: &str, key: &str) -> &'static str {
    const TABLE: &[(&str, &str, &str)] = &[
        ("new_game", "Yeni Oyun", "New Game"),
        ("continue", "Devam Et", "Continue"),
        ("load", "Yükle", "Load"),
        ("quit", "Çıkış", "Quit"),
        ("language", "Dil", "Language"),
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
        ("game_over", "Oyun Bitti", "Game Over"),
        ("retry", "Son kayıttan devam et", "Continue from last save"),
        ("yes", "Evet", "Yes"),
        ("no", "Hayır", "No"),
        (
            "battle_intro",
            "{name} yolunu kesti!",
            "{name} blocks the way!",
        ),
        ("battle_attack", "SALDIR! (Z)", "ATTACK! (Z)"),
        ("battle_defend", "KAÇ!", "DODGE!"),
        ("battle_win", "Kazandınız!", "You won!"),
        ("battle_lose", "Parti düştü...", "The party has fallen..."),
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
/// ASCII only) and a warning. `smooth: false` keeps pixel fonts crisp.
pub fn load_font(game_dir: &Path, name: &str, smooth: bool) -> Option<Font> {
    if name.is_empty() {
        log::warn!(
            "game.ron: 'font' yok; yerleşik font yalnızca ASCII çizer (Türkçe karakterler bozuk görünür) / \
             no font set; the built-in font is ASCII only"
        );
        return None;
    }
    let path = game_dir.join("assets").join("fonts").join(name);
    let bytes = match data::vfs::read(&path) {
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
        Ok(mut font) => {
            if !smooth {
                font.set_filter(FilterMode::Nearest);
            }
            Some(font)
        }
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
    fn names_and_time() {
        assert_eq!(display_name("ada"), "Ada");
        assert_eq!(display_name("çınar"), "Çınar");
        assert_eq!(display_name("eski_anahtar"), "Eski anahtar");
        assert_eq!(display_name(""), "");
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
        assert_eq!(builtin_ui_text("tr-tr", "save"), "Kaydet");
        assert_eq!(builtin_ui_text("en-us", "save"), "Save");
        assert_eq!(builtin_ui_text("en-us", "nope"), "???");
    }
}
