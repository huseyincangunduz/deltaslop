//! Dialogue text: inline markup (DESIGN.md §6.2), word wrap and the
//! typewriter effect.
//!
//! Markup: `{b}..{/b}` bold, `{shake}..{/shake}`, `{color=red}..{/color}`
//! (names or `#rrggbb`), `{w=0.5}` pause. `{var:..}` is already replaced by
//! the interpreter. Unknown tags are shown as plain text.
//!
//! Parsing and layout are pure (the text measurer is passed in) so they are
//! unit-tested without a window.

/// How a glyph looks.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Style {
    pub bold: bool,
    pub shake: bool,
    /// RGB; `None` = default text color.
    pub color: Option<[u8; 3]>,
}

/// One character placed on the text area, relative to its top-left.
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub ch: char,
    pub x: f32,
    /// Line index; the renderer turns it into pixels.
    pub line: usize,
    pub style: Style,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    pub glyphs: Vec<Glyph>,
    /// `(glyph index, seconds)`: pause before that glyph appears.
    pub pauses: Vec<(usize, f32)>,
    pub lines: usize,
}

#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Char(char, Style),
    Pause(f32),
}

fn named_color(name: &str) -> Option<[u8; 3]> {
    Some(match name {
        "red" => [230, 70, 70],
        "green" => [90, 200, 90],
        "blue" => [90, 140, 240],
        "yellow" => [240, 220, 80],
        "orange" => [240, 150, 60],
        "purple" => [180, 110, 230],
        "pink" => [240, 130, 190],
        "cyan" => [90, 220, 230],
        "gray" | "grey" => [150, 150, 150],
        "white" => [255, 255, 255],
        "black" => [0, 0, 0],
        hex if hex.len() == 7 && hex.starts_with('#') => {
            let p = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
            [p(1)?, p(3)?, p(5)?]
        }
        _ => return None,
    })
}

/// Splits text into styled characters and pauses.
fn parse(text: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut style = Style::default();
    let mut colors: Vec<Option<[u8; 3]>> = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '{' {
            if let Some(end) = rest.find('}') {
                let tag = &rest[1..end];
                let known = match tag {
                    "b" => {
                        style.bold = true;
                        true
                    }
                    "/b" => {
                        style.bold = false;
                        true
                    }
                    "shake" => {
                        style.shake = true;
                        true
                    }
                    "/shake" => {
                        style.shake = false;
                        true
                    }
                    "/color" => {
                        style.color = colors.pop().flatten();
                        true
                    }
                    _ => {
                        if let Some(name) = tag.strip_prefix("color=") {
                            match named_color(name) {
                                Some(rgb) => {
                                    colors.push(style.color);
                                    style.color = Some(rgb);
                                    true
                                }
                                None => {
                                    log::warn!("bilinmeyen renk '{name}' / unknown color");
                                    false
                                }
                            }
                        } else if let Some(secs) = tag.strip_prefix("w=") {
                            match secs.parse::<f32>() {
                                Ok(s) => {
                                    out.push(Piece::Pause(s.max(0.0)));
                                    true
                                }
                                Err(_) => false,
                            }
                        } else {
                            false
                        }
                    }
                };
                if known {
                    rest = &rest[end + 1..];
                    continue;
                }
            }
        }
        out.push(Piece::Char(c, style));
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Lays out `text` in lines no wider than `max_width`, breaking at spaces.
/// `advance(ch)` is the width of a character.
pub fn layout(text: &str, max_width: f32, advance: &dyn Fn(char) -> f32) -> Layout {
    let pieces = parse(text);
    let mut out = Layout {
        lines: 1,
        ..Default::default()
    };
    let mut x = 0.0;
    let mut line = 0;

    // Group into words (with their trailing pauses) so a word moves to the
    // next line as a whole.
    let mut i = 0;
    while i < pieces.len() {
        match &pieces[i] {
            Piece::Pause(s) => {
                out.pauses.push((out.glyphs.len(), *s));
                i += 1;
            }
            Piece::Char('\n', _) => {
                line += 1;
                x = 0.0;
                i += 1;
            }
            Piece::Char(' ', style) => {
                if x > 0.0 {
                    out.glyphs.push(Glyph {
                        ch: ' ',
                        x,
                        line,
                        style: *style,
                    });
                    x += advance(' ');
                }
                i += 1;
            }
            Piece::Char(..) => {
                let start = i;
                let mut width = 0.0;
                while let Some(Piece::Char(c, _)) = pieces.get(i) {
                    if *c == ' ' || *c == '\n' {
                        break;
                    }
                    width += advance(*c);
                    i += 1;
                }
                if x > 0.0 && x + width > max_width {
                    // Drop the space that ended the previous line.
                    if out
                        .glyphs
                        .last()
                        .is_some_and(|g| g.ch == ' ' && g.line == line)
                    {
                        out.glyphs.pop();
                    }
                    line += 1;
                    x = 0.0;
                }
                for p in &pieces[start..i] {
                    if let Piece::Char(c, style) = p {
                        // A single word wider than the box is split anywhere.
                        if x > 0.0 && x + advance(*c) > max_width {
                            line += 1;
                            x = 0.0;
                        }
                        out.glyphs.push(Glyph {
                            ch: *c,
                            x,
                            line,
                            style: *style,
                        });
                        x += advance(*c);
                    }
                }
            }
        }
    }
    out.lines = line + 1;
    out
}

/// Reveals glyphs over time.
#[derive(Debug, Clone)]
pub struct Typewriter {
    shown: f32,
    pause_left: f32,
    next_pause: usize,
    total: usize,
    pauses: Vec<(usize, f32)>,
    /// Characters per second.
    speed: f32,
}

impl Typewriter {
    pub fn new(layout: &Layout, speed: f32) -> Self {
        Self {
            shown: 0.0,
            pause_left: 0.0,
            next_pause: 0,
            total: layout.glyphs.len(),
            pauses: layout.pauses.clone(),
            speed: speed.max(1.0),
        }
    }

    pub fn update(&mut self, mut dt: f32) {
        while dt > 0.0 && !self.done() {
            if self.pause_left > 0.0 {
                let used = self.pause_left.min(dt);
                self.pause_left -= used;
                dt -= used;
                continue;
            }
            // Stop at the next pause point, if it comes before the end of this frame.
            let target = self.shown + dt * self.speed;
            match self.pauses.get(self.next_pause) {
                Some(&(at, secs)) if (at as f32) <= target && (at as f32) >= self.shown => {
                    dt -= (at as f32 - self.shown) / self.speed;
                    self.shown = at as f32;
                    self.pause_left = secs;
                    self.next_pause += 1;
                }
                _ => {
                    self.shown = target.min(self.total as f32);
                    dt = 0.0;
                }
            }
        }
    }

    /// Number of glyphs visible now.
    pub fn visible(&self) -> usize {
        self.shown as usize
    }

    pub fn done(&self) -> bool {
        self.visible() >= self.total
    }

    pub fn finish(&mut self) {
        self.shown = self.total as f32;
        self.pause_left = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character is 10 px wide.
    fn mono(_: char) -> f32 {
        10.0
    }

    fn text_of(l: &Layout, line: usize) -> String {
        l.glyphs
            .iter()
            .filter(|g| g.line == line)
            .map(|g| g.ch)
            .collect()
    }

    #[test]
    fn wraps_at_word_boundaries() {
        let l = layout("merhaba dünya nasılsın", 100.0, &mono);
        assert_eq!(l.lines, 3);
        assert_eq!(text_of(&l, 0), "merhaba");
        assert_eq!(text_of(&l, 1), "dünya");
        assert_eq!(text_of(&l, 2), "nasılsın");
    }

    #[test]
    fn explicit_newline_and_long_words() {
        let l = layout("a\nbbbbbbbbbbbb", 50.0, &mono);
        assert_eq!(text_of(&l, 0), "a");
        assert_eq!(text_of(&l, 1), "bbbbb");
        assert_eq!(l.lines, 4);
    }

    #[test]
    fn markup_styles() {
        let l = layout(
            "a{b}b{/b}{color=red}c{color=#00ff00}d{/color}e{/color}{shake}f",
            1000.0,
            &mono,
        );
        let s: Vec<Style> = l.glyphs.iter().map(|g| g.style).collect();
        assert_eq!(text_of(&l, 0), "abcdef");
        assert!(!s[0].bold && s[1].bold && !s[2].bold);
        assert_eq!(s[2].color, Some([230, 70, 70]));
        assert_eq!(s[3].color, Some([0, 255, 0]));
        assert_eq!(
            s[4].color,
            Some([230, 70, 70]),
            "nested color restores the outer one"
        );
        assert_eq!(s[5].color, None);
        assert!(s[5].shake);
    }

    #[test]
    fn unknown_tags_stay_as_text() {
        let l = layout("{foo}x", 1000.0, &mono);
        assert_eq!(text_of(&l, 0), "{foo}x");
    }

    #[test]
    fn pauses_are_recorded_at_glyph_index() {
        let l = layout("ab{w=0.5}cd", 1000.0, &mono);
        assert_eq!(l.pauses, vec![(2, 0.5)]);
    }

    #[test]
    fn typewriter_reveals_and_pauses() {
        let l = layout("ab{w=1}cd", 1000.0, &mono);
        let mut t = Typewriter::new(&l, 10.0);
        t.update(0.15);
        assert_eq!(t.visible(), 1);
        t.update(0.1);
        assert_eq!(t.visible(), 2, "stops at the pause");
        t.update(0.5);
        assert_eq!(t.visible(), 2, "still pausing");
        t.update(0.6);
        assert!(t.visible() >= 3);
        t.finish();
        assert!(t.done());
        assert_eq!(t.visible(), 4);
    }
}
