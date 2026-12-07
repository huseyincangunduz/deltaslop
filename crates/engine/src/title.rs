//! Title screen (`Title` mode): continue, new game, load, language, quit.

use data::{GameConfig, SaveFile, SaveStore, SlotStatus};
use macroquad::prelude::*;

use crate::input::{Action, InputState};
use crate::lang::Texts;
use crate::menu::{draw_message, language_label, next_language, Purpose, SlotList};
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::ui::{step_selection, Painter, DIM, PAD};

pub enum TitleAction {
    None,
    NewGame,
    Load(Box<SaveFile>),
    /// Switch to this language (the main loop rebuilds the title).
    SetLang(String),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    Continue,
    NewGame,
    Load,
    Language,
    Quit,
}

pub struct Title {
    painter: Painter,
    texts: Texts,
    languages: Vec<(String, String)>,
    title: String,
    manual_slots: u32,
    entries: Vec<Entry>,
    selected: usize,
    slots: Option<SlotList>,
    message: Option<String>,
}

impl Title {
    pub fn new(
        painter: Painter,
        config: &GameConfig,
        store: &SaveStore,
        texts: Texts,
        languages: Vec<(String, String)>,
        selected: Option<usize>,
    ) -> Self {
        // Continue and Load only make sense when there is something to load.
        let has_save = store.latest(config.save_slots).is_some();
        let mut entries = if has_save {
            vec![Entry::Continue, Entry::NewGame, Entry::Load]
        } else {
            vec![Entry::NewGame]
        };
        if languages.len() > 1 {
            entries.push(Entry::Language);
        }
        entries.push(Entry::Quit);
        // The title may be translated too (`game_title` in ui.ron).
        let title = texts
            .get("game_title")
            .map_or_else(|| config.title.clone(), String::from);
        Self {
            painter,
            texts,
            languages,
            title,
            manual_slots: config.save_slots,
            selected: selected.unwrap_or(0).min(entries.len() - 1),
            entries,
            slots: None,
            message: None,
        }
    }

    /// Selected entry; kept when the title is rebuilt in a new language.
    pub fn selected(&self) -> usize {
        self.selected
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
                    self.message = Some(format!("{}\n{e}", self.texts.ui("load_failed")));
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
            Entry::Language => next_language(&self.languages, &self.texts.locale)
                .map_or(TitleAction::None, TitleAction::SetLang),
            Entry::Load => {
                self.slots = Some(SlotList::new(Purpose::Load, store, self.manual_slots));
                TitleAction::None
            }
            Entry::Continue => match store.latest(self.manual_slots) {
                Some((_, file)) => TitleAction::Load(Box::new(file)),
                None => {
                    self.message = Some(self.texts.ui("load_failed"));
                    TitleAction::None
                }
            },
        }
    }

    pub fn draw(&self, config: &GameConfig) {
        let p = &self.painter;
        let (w, h) = (VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32);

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
            list.draw(p, &self.texts, config);
        } else {
            let entries: Vec<(String, bool)> = self
                .entries
                .iter()
                .map(|e| {
                    let label = match e {
                        Entry::Continue => self.texts.ui("continue"),
                        Entry::NewGame => self.texts.ui("new_game"),
                        Entry::Load => self.texts.ui("load"),
                        Entry::Language => language_label(&self.texts, &self.languages),
                        Entry::Quit => self.texts.ui("quit"),
                    };
                    (label, true)
                })
                .collect();
            let lw = entries.iter().map(|(s, _)| p.width(s)).fold(0.0, f32::max)
                + 2.0 * PAD
                + p.indent();
            let lh = p.list_height(entries.len());
            let r = Rect::new(((w - lw) / 2.0).round(), (h * 0.5).round(), lw, lh);
            p.list(r, &entries, Some(self.selected));
        }
        p.text(&config.version, 8.0, h - 8.0, DIM);

        if let Some(m) = &self.message {
            draw_message(p, m);
        }
    }
}
