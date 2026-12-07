//! The default game over screen (`GameOver` mode, DESIGN.md §2.1).
//!
//! Shown when a script runs `game_over` and the game has no
//! `on game_over:` hook, or when the hook itself runs `game_over`.
//! Choices: continue from the latest save (if there is one) or go back to
//! the title.

use data::{SaveFile, SaveStore};
use macroquad::prelude::*;

use crate::input::{Action, InputState};
use crate::lang::Texts;
use crate::menu::draw_message;
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::ui::{step_selection, Painter, PAD};

/// Seconds for the screen to fade in; input waits until then.
const FADE_IN: f32 = 1.5;

pub enum GameOverAction {
    None,
    Load(Box<SaveFile>),
    ToTitle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    Retry,
    ToTitle,
}

pub struct GameOverScreen {
    painter: Painter,
    entries: Vec<Entry>,
    selected: usize,
    time: f32,
    message: Option<String>,
}

impl GameOverScreen {
    pub fn new(painter: Painter, store: &SaveStore, manual_slots: u32) -> Self {
        let mut entries = Vec::new();
        if store.latest(manual_slots).is_some() {
            entries.push(Entry::Retry);
        }
        entries.push(Entry::ToTitle);
        Self {
            painter,
            entries,
            selected: 0,
            time: 0.0,
            message: None,
        }
    }

    pub fn update(
        &mut self,
        input: &InputState,
        dt: f32,
        store: &SaveStore,
        manual_slots: u32,
        texts: &Texts,
    ) -> GameOverAction {
        self.time += dt;
        if self.time < FADE_IN {
            return GameOverAction::None;
        }
        if self.message.is_some() {
            if input.pressed(Action::Confirm) || input.pressed(Action::Cancel) {
                self.message = None;
            }
            return GameOverAction::None;
        }
        step_selection(
            &mut self.selected,
            self.entries.len(),
            input.pressed(Action::Up),
            input.pressed(Action::Down),
        );
        if !input.pressed(Action::Confirm) {
            return GameOverAction::None;
        }
        match self.entries[self.selected] {
            Entry::ToTitle => GameOverAction::ToTitle,
            // Read again now: the file could have changed meanwhile.
            Entry::Retry => match store.latest(manual_slots) {
                Some((_, file)) => GameOverAction::Load(Box::new(file)),
                None => {
                    self.message = Some(texts.ui("load_failed"));
                    GameOverAction::None
                }
            },
        }
    }

    pub fn draw(&self, texts: &Texts) {
        let p = &self.painter;
        let (w, h) = (VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32);
        let k = (self.time / FADE_IN).min(1.0);
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, k));

        let title = texts.ui("game_over");
        let size = 40;
        let tw = measure_text(&title, p.font(), size, 1.0).width;
        draw_text_ex(
            &title,
            ((w - tw) / 2.0).round(),
            (h * 0.38).round(),
            TextParams {
                font: p.font(),
                font_size: size,
                color: Color::new(0.85, 0.15, 0.15, k),
                ..Default::default()
            },
        );
        if k < 1.0 {
            return;
        }

        let entries: Vec<(String, bool)> = self
            .entries
            .iter()
            .map(|e| {
                let label = match e {
                    Entry::Retry => texts.ui("retry"),
                    Entry::ToTitle => texts.ui("to_title"),
                };
                (label, true)
            })
            .collect();
        let lw =
            entries.iter().map(|(s, _)| p.width(s)).fold(0.0, f32::max) + 2.0 * PAD + p.indent();
        let lh = p.list_height(entries.len());
        let r = Rect::new(((w - lw) / 2.0).round(), (h * 0.55).round(), lw, lh);
        p.list(r, &entries, Some(self.selected));

        if let Some(m) = &self.message {
            draw_message(p, m);
        }
    }
}
