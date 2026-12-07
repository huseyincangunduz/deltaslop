//! Debug console (DESIGN.md §10): `` ` `` or F12 opens it, Esc or F12
//! closes it. A typed line is one line of `.story` script, run on the main
//! channel (`set flags.x = 1`, `jump label`, `teleport ev kapi`,
//! `give item elma`, `battle haydut`...). The game keeps running while it
//! is open, without player input, so the result shows at once.
//!
//! Text editing reads the keyboard directly instead of through
//! [`crate::input`]: typing is characters, not game actions.

use std::collections::VecDeque;

use macroquad::prelude::*;

use crate::screen::VIRTUAL_WIDTH;
use crate::ui::{draw_panel, Painter};

const OUTPUT_LINES: usize = 6;
const HISTORY_MAX: usize = 50;
const ERROR_COLOR: Color = Color::new(1.0, 0.45, 0.45, 1.0);
const ECHO_COLOR: Color = Color::new(0.6, 0.8, 1.0, 1.0);

pub struct Console {
    painter: Painter,
    open: bool,
    input: String,
    /// Lines run before, newest last; Up/Down walk through them.
    history: Vec<String>,
    /// Index into `history` while browsing it.
    browsing: Option<usize>,
    output: VecDeque<(String, Color)>,
    /// Blinking caret clock.
    blink: f32,
}

/// What the player did in the console this frame.
pub enum ConsoleEvent {
    None,
    /// Enter on a non-empty line.
    Run(String),
}

impl Console {
    /// Text at half the game's font size, so a few lines fit at the top.
    pub fn new(game_painter: &Painter) -> Self {
        let size = (game_painter.size() / 2).max(12);
        Self {
            painter: Painter::new(game_painter.font().cloned(), size, None),
            open: false,
            input: String::new(),
            history: Vec::new(),
            browsing: None,
            output: VecDeque::new(),
            blink: 0.0,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
        self.blink = 0.0;
        // Characters typed before (and the key that opened it) are dropped.
        while get_char_pressed().is_some() {}
        if self.output.is_empty() {
            self.print(
                "script satırı yazın, Enter ile çalışır; help / Esc kapatır",
                GRAY,
            );
        }
    }

    pub fn print(&mut self, line: impl Into<String>, color: Color) {
        self.output.push_back((line.into(), color));
        while self.output.len() > OUTPUT_LINES {
            self.output.pop_front();
        }
    }

    pub fn print_error(&mut self, line: impl Into<String>) {
        self.print(line, ERROR_COLOR);
    }

    pub fn clear_output(&mut self) {
        self.output.clear();
    }

    /// Handles typing for one frame.
    pub fn update(&mut self, dt: f32) -> ConsoleEvent {
        self.blink += dt;
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::F12) {
            self.open = false;
            return ConsoleEvent::None;
        }
        while let Some(c) = get_char_pressed() {
            // Control characters (Enter, Backspace, Tab...) are keys, below.
            if !c.is_control() {
                self.input.push(c);
                self.browsing = None;
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            self.input.pop();
        }
        if is_key_pressed(KeyCode::Up) && !self.history.is_empty() {
            let i = match self.browsing {
                Some(i) => i.saturating_sub(1),
                None => self.history.len() - 1,
            };
            self.browsing = Some(i);
            self.input = self.history[i].clone();
        }
        if is_key_pressed(KeyCode::Down) {
            if let Some(i) = self.browsing {
                if i + 1 < self.history.len() {
                    self.browsing = Some(i + 1);
                    self.input = self.history[i + 1].clone();
                } else {
                    self.browsing = None;
                    self.input.clear();
                }
            }
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            let line = std::mem::take(&mut self.input).trim().to_string();
            self.browsing = None;
            if line.is_empty() {
                return ConsoleEvent::None;
            }
            if self.history.last() != Some(&line) {
                self.history.push(line.clone());
                if self.history.len() > HISTORY_MAX {
                    self.history.remove(0);
                }
            }
            self.print(format!("> {line}"), ECHO_COLOR);
            return ConsoleEvent::Run(line);
        }
        ConsoleEvent::None
    }

    pub fn draw(&self) {
        if !self.open {
            return;
        }
        let p = &self.painter;
        let lines = OUTPUT_LINES + 1;
        let r = Rect::new(4.0, 4.0, VIRTUAL_WIDTH as f32 - 8.0, p.list_height(lines));
        draw_panel(r);
        let x = r.x + 10.0;
        for (i, (line, color)) in self.output.iter().enumerate() {
            p.text(line, x, p.baseline(r.y, i), *color);
        }
        // The input line shows its end when it is too long to fit.
        let prompt = "~ ";
        let room = r.w - 20.0 - p.width(prompt) - p.width("_");
        let mut shown: &str = &self.input;
        while p.width(shown) > room {
            let mut chars = shown.chars();
            chars.next();
            shown = chars.as_str();
        }
        let caret = if ((self.blink * 2.0) as u32).is_multiple_of(2) {
            "_"
        } else {
            ""
        };
        p.text(
            &format!("{prompt}{shown}{caret}"),
            x,
            p.baseline(r.y, OUTPUT_LINES),
            YELLOW,
        );
    }
}

/// Lines for `help`.
pub const HELP: &[&str] = &[
    "Her satır bir script komutudur / each line is a script command:",
    "set flags.x = 1    give item elma 2    give money 25 altın",
    "jump <label>    teleport <oda> <spawn>    battle <savaş>",
    "join/leave <karakter>    heal party    music <id>",
    "clear: çıktıyı sil / clear output",
];
