//! Title screen (`Title` mode): continue, new game, load, quit.

use data::{GameConfig, SaveFile, SaveStore, SlotStatus};
use macroquad::prelude::*;

use crate::input::{Action, InputState};
use crate::menu::{draw_message, Purpose, SlotList};
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::ui::{step_selection, ui_text, Painter, DIM, PAD};

pub enum TitleAction {
    None,
    NewGame,
    Load(Box<SaveFile>),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    Continue,
    NewGame,
    Load,
    Quit,
}

impl Entry {
    fn key(self) -> &'static str {
        match self {
            Entry::Continue => "continue",
            Entry::NewGame => "new_game",
            Entry::Load => "load",
            Entry::Quit => "quit",
        }
    }
}

pub struct Title {
    painter: Painter,
    title: String,
    lang: String,
    manual_slots: u32,
    entries: Vec<Entry>,
    selected: usize,
    slots: Option<SlotList>,
    message: Option<String>,
}

impl Title {
    pub fn new(painter: Painter, config: &GameConfig, store: &SaveStore) -> Self {
        // Continue and Load only make sense when there is something to load.
        let has_save = store.latest(config.save_slots).is_some();
        let entries = if has_save {
            vec![Entry::Continue, Entry::NewGame, Entry::Load, Entry::Quit]
        } else {
            vec![Entry::NewGame, Entry::Quit]
        };
        Self {
            painter,
            title: config.title.clone(),
            lang: config.source_lang.clone(),
            manual_slots: config.save_slots,
            entries,
            selected: 0,
            slots: None,
            message: None,
        }
    }

    pub fn update(&mut self, input: &InputState, store: &SaveStore) -> TitleAction {
        let back = input.pressed(Action::Cancel) || input.pressed(Action::Menu);
        if self.message.is_some() {
            if input.pressed(Action::Confirm) || back {
                self.message = None;
            }
            return TitleAction::None;
        }
        if let Some(list) = &mut self.slots {
            if back {
                self.slots = None;
                return TitleAction::None;
            }
            return match list.update(input) {
                Some((_, SlotStatus::Saved(file))) => TitleAction::Load(file.clone()),
                Some((_, SlotStatus::Unreadable(e))) => {
                    self.message = Some(format!("{}\n{e}", ui_text(&self.lang, "load_failed")));
                    TitleAction::None
                }
                _ => TitleAction::None,
            };
        }

        step_selection(
            &mut self.selected,
            self.entries.len(),
            input.pressed(Action::Up),
            input.pressed(Action::Down),
        );
        if !input.pressed(Action::Confirm) {
            return TitleAction::None;
        }
        match self.entries[self.selected] {
            Entry::NewGame => TitleAction::NewGame,
            Entry::Quit => TitleAction::Quit,
            Entry::Load => {
                self.slots = Some(SlotList::new(Purpose::Load, store, self.manual_slots));
                TitleAction::None
            }
            Entry::Continue => match store.latest(self.manual_slots) {
                Some((_, file)) => TitleAction::Load(Box::new(file)),
                None => {
                    self.message = Some(ui_text(&self.lang, "load_failed").to_string());
                    TitleAction::None
                }
            },
        }
    }

    pub fn draw(&self, config: &GameConfig) {
        let p = &self.painter;
        let (w, h) = (VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32);

        // Title, drawn twice as large by scaling the text params.
        let size = 36;
        let tw = measure_text(&self.title, p.font(), size, 1.0).width;
        draw_text_ex(
            &self.title,
            ((w - tw) / 2.0).round(),
            (h * 0.3).round(),
            TextParams {
                font: p.font(),
                font_size: size,
                color: WHITE,
                ..Default::default()
            },
        );

        if let Some(list) = &self.slots {
            list.draw(p, &self.lang, &config.currency);
        } else {
            let entries: Vec<(String, bool)> = self
                .entries
                .iter()
                .map(|e| (ui_text(&self.lang, e.key()).to_string(), true))
                .collect();
            let lw = entries.iter().map(|(s, _)| p.width(s)).fold(0.0, f32::max) + 2.0 * PAD + 16.0;
            let lh = Painter::list_height(entries.len());
            let r = Rect::new(((w - lw) / 2.0).round(), (h * 0.5).round(), lw, lh);
            p.list(r, &entries, Some(self.selected));
        }
        p.text(&config.version, 8.0, h - 8.0, DIM);

        if let Some(m) = &self.message {
            draw_message(p, m);
        }
    }
}
