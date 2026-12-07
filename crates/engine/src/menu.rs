//! In-game menu (`Menu` mode, DESIGN.md §2.1): items, money, save, load.
//!
//! The menu is a small stack of screens: the top one takes input, all of
//! them are drawn (a slot list opens over the main list). It never touches
//! the disk or the game state itself; it returns a [`MenuAction`] and the
//! game carries it out, then reports back with [`MenuStack::saved`].

use data::{GameConfig, GameState, SaveFile, SaveStore, Slot, SlotStatus};
use macroquad::prelude::*;
use story::ThreadId;

use crate::input::{Action, InputState};
use crate::lang::Texts;
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::ui::{draw_panel, format_time, step_selection, Painter, DIM, PAD};

const MARGIN: f32 = 16.0;
/// Narrowest the main list gets.
const MAIN_W: f32 = 190.0;

/// What the menu asks the game to do.
#[derive(Debug)]
pub enum MenuAction {
    None,
    Save(Slot),
    Load(Box<SaveFile>),
    /// The last screen was closed.
    Closed,
    ToTitle,
    /// Switch to this language.
    SetLang(String),
}

/// What the menu can see this frame.
pub struct MenuCtx<'a> {
    pub state: &'a GameState,
    pub config: &'a GameConfig,
    pub store: &'a SaveStore,
    pub texts: &'a Texts,
    /// Choosable languages: (locale, its own name).
    pub languages: &'a [(String, String)],
    /// `Err` holds the UI text key explaining why saving is not possible.
    pub can_save: Result<(), &'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Save,
    Load,
}

/// A list of save slots, for saving or loading.
pub struct SlotList {
    purpose: Purpose,
    manual_slots: u32,
    slots: Vec<(Slot, SlotStatus)>,
    selected: usize,
}

impl SlotList {
    /// Saving lists the manual slots; loading lists the autosave first.
    pub fn new(purpose: Purpose, store: &SaveStore, manual_slots: u32) -> Self {
        let mut list = Self {
            purpose,
            manual_slots: manual_slots.max(1),
            slots: Vec::new(),
            selected: 0,
        };
        list.refresh(store);
        list
    }

    /// Re-reads every slot from disk.
    pub fn refresh(&mut self, store: &SaveStore) {
        let auto = (self.purpose == Purpose::Load).then_some(Slot::Auto);
        self.slots = auto
            .into_iter()
            .chain((1..=self.manual_slots).map(Slot::Manual))
            .map(|slot| (slot, store.status(slot)))
            .collect();
    }

    /// Returns the picked slot when Confirm is pressed.
    pub fn update(&mut self, input: &InputState) -> Option<&(Slot, SlotStatus)> {
        step_selection(
            &mut self.selected,
            self.slots.len(),
            input.pressed(Action::Up),
            input.pressed(Action::Down),
        );
        if input.pressed(Action::Confirm) {
            return self.slots.get(self.selected);
        }
        None
    }

    pub fn draw(&self, painter: &Painter, lang: &Texts, config: &GameConfig) {
        let entries: Vec<(String, bool)> = self
            .slots
            .iter()
            .map(|(slot, status)| {
                let name = match slot {
                    Slot::Auto => lang.ui("autosave"),
                    Slot::Manual(n) => format!("{} {n}", lang.ui("slot")),
                };
                let (detail, enabled) = match status {
                    SlotStatus::Empty => (lang.ui("empty"), self.purpose == Purpose::Save),
                    SlotStatus::Unreadable(_) => (lang.ui("unreadable"), false),
                    SlotStatus::Saved(file) => (slot_summary(&file.state, lang, config), true),
                };
                (format!("{name:<10} {detail}"), enabled)
            })
            .collect();
        let h = painter.list_height(entries.len());
        let r = Rect::new(
            MARGIN,
            (VIRTUAL_HEIGHT as f32 - h) / 2.0,
            VIRTUAL_WIDTH as f32 - 2.0 * MARGIN,
            h,
        );
        let title = lang.ui(match self.purpose {
            Purpose::Save => "save",
            Purpose::Load => "load",
        });
        let tag = Rect::new(r.x, r.y - 30.0, painter.width(&title) + 2.0 * PAD, 28.0);
        draw_panel(tag);
        painter.text(&title, tag.x + PAD, tag.y + 20.0, YELLOW);
        painter.list(r, &entries, Some(self.selected));
    }
}

/// `Ada · Bahce · 0:12:34 · 250 altın`
fn slot_summary(state: &GameState, texts: &Texts, config: &GameConfig) -> String {
    format!(
        "{} · {} · {} · {}",
        texts.character(state.leader().unwrap_or("?")),
        texts.room(&state.current_room),
        format_time(state.play_time),
        texts.money(state.wallet, config)
    )
}

#[derive(Debug, Clone, Copy)]
enum Pending {
    Save(Slot),
    ToTitle,
}

enum Screen {
    Main {
        selected: usize,
    },
    Items {
        selected: usize,
    },
    Slots(SlotList),
    Confirm {
        text: &'static str,
        selected: usize,
        on_yes: Pending,
    },
    Message(String),
}

const MAIN_ENTRIES: [&str; 5] = ["items", "save", "load", "language", "to_title"];

pub struct MenuStack {
    screens: Vec<Screen>,
    painter: Painter,
    /// Script waiting on `save_point`; answered when the menu closes.
    pub thread: Option<ThreadId>,
    /// Opened at a save point: close everything once a save is done.
    close_after_save: bool,
}

impl MenuStack {
    /// The pause menu (C / Esc).
    pub fn main(painter: Painter) -> Self {
        Self {
            screens: vec![Screen::Main { selected: 0 }],
            painter,
            thread: None,
            close_after_save: false,
        }
    }

    /// A save point: straight to the save slots, or a message if saving is
    /// disabled right now.
    pub fn save_point(painter: Painter, thread: Option<ThreadId>, ctx: &MenuCtx) -> Self {
        let lang = ctx.texts;
        let screen = match ctx.can_save {
            Ok(()) => Screen::Slots(SlotList::new(
                Purpose::Save,
                ctx.store,
                ctx.config.save_slots,
            )),
            Err(key) => Screen::Message(lang.ui(key)),
        };
        Self {
            screens: vec![screen],
            painter,
            thread,
            close_after_save: true,
        }
    }

    /// Opened at a save point (saving there follows looser rules).
    pub fn is_save_point(&self) -> bool {
        self.close_after_save
    }

    /// The game wrote (or failed to write) a save that this menu asked for.
    pub fn saved(&mut self, result: Result<(), String>, ctx: &MenuCtx) {
        let lang = ctx.texts;
        for s in &mut self.screens {
            if let Screen::Slots(list) = s {
                list.refresh(ctx.store);
            }
        }
        let text = match result {
            Ok(()) => lang.ui("saved"),
            Err(e) => format!("{}\n{e}", lang.ui("save_failed")),
        };
        self.screens.push(Screen::Message(text));
    }

    /// The load the menu asked for failed.
    pub fn load_failed(&mut self, message: String) {
        self.screens.push(Screen::Message(message));
    }

    pub fn update(&mut self, input: &InputState, ctx: &MenuCtx) -> MenuAction {
        let lang = ctx.texts;
        let back = input.pressed(Action::Cancel) || input.pressed(Action::Menu);
        let (up, down) = (input.pressed(Action::Up), input.pressed(Action::Down));
        let confirm = input.pressed(Action::Confirm);

        let Some(top) = self.screens.last_mut() else {
            return MenuAction::Closed;
        };
        let mut push = None;
        let mut pop = back;
        let mut action = MenuAction::None;
        match top {
            Screen::Main { selected } => {
                step_selection(selected, MAIN_ENTRIES.len(), up, down);
                if confirm {
                    push = Some(match MAIN_ENTRIES[*selected] {
                        "items" => Screen::Items { selected: 0 },
                        "save" => match ctx.can_save {
                            Ok(()) => Screen::Slots(SlotList::new(
                                Purpose::Save,
                                ctx.store,
                                ctx.config.save_slots,
                            )),
                            Err(key) => Screen::Message(lang.ui(key)),
                        },
                        "load" => Screen::Slots(SlotList::new(
                            Purpose::Load,
                            ctx.store,
                            ctx.config.save_slots,
                        )),
                        "language" => {
                            return match next_language(ctx.languages, &lang.locale) {
                                Some(next) => MenuAction::SetLang(next),
                                None => MenuAction::None,
                            };
                        }
                        _ => Screen::Confirm {
                            text: "title_confirm",
                            selected: 1,
                            on_yes: Pending::ToTitle,
                        },
                    });
                }
            }
            Screen::Items { selected } => {
                step_selection(selected, ctx.state.inventory.len(), up, down);
            }
            Screen::Slots(list) => {
                let purpose = list.purpose;
                match (purpose, list.update(input)) {
                    (_, None) => {}
                    (Purpose::Save, Some((slot, SlotStatus::Empty))) => {
                        action = MenuAction::Save(*slot);
                    }
                    (Purpose::Save, Some((slot, _))) => {
                        push = Some(Screen::Confirm {
                            text: "overwrite",
                            selected: 1,
                            on_yes: Pending::Save(*slot),
                        });
                    }
                    (Purpose::Load, Some((_, SlotStatus::Saved(file)))) => {
                        action = MenuAction::Load(file.clone());
                    }
                    (Purpose::Load, Some((_, SlotStatus::Unreadable(e)))) => {
                        push = Some(Screen::Message(format!("{}\n{e}", lang.ui("load_failed"))));
                    }
                    (Purpose::Load, Some((_, SlotStatus::Empty))) => {}
                }
            }
            Screen::Confirm {
                selected, on_yes, ..
            } => {
                step_selection(selected, 2, up, down);
                if confirm {
                    pop = true;
                    if *selected == 0 {
                        action = match *on_yes {
                            Pending::Save(slot) => MenuAction::Save(slot),
                            Pending::ToTitle => MenuAction::ToTitle,
                        };
                    }
                }
            }
            Screen::Message(_) => {
                if confirm || back {
                    pop = true;
                    // The message after a save at a save point ends the visit.
                    let after_save = self.screens.len() > 1;
                    if self.close_after_save && after_save {
                        self.screens.clear();
                    }
                }
            }
        }

        if let Some(screen) = push {
            self.screens.push(screen);
        } else if pop {
            self.screens.pop();
        }
        if self.screens.is_empty() && matches!(action, MenuAction::None) {
            return MenuAction::Closed;
        }
        action
    }

    pub fn draw(&self, ctx: &MenuCtx) {
        let lang = ctx.texts;
        let p = &self.painter;
        for screen in &self.screens {
            match screen {
                Screen::Main { selected } => {
                    let entries = main_entries(ctx);
                    let w = main_width(p, &entries);
                    let r = Rect::new(MARGIN, MARGIN, w, p.list_height(entries.len()));
                    p.list(r, &entries, Some(*selected));
                    self.draw_status(ctx);
                }
                Screen::Items { selected } => {
                    let entries: Vec<(String, bool)> = if ctx.state.inventory.is_empty() {
                        vec![(lang.ui("no_items"), false)]
                    } else {
                        ctx.state
                            .inventory
                            .iter()
                            .map(|(id, n)| (format!("{:<16} x{n}", lang.item(id)), true))
                            .collect()
                    };
                    let x = MARGIN * 2.0 + main_width(p, &main_entries(ctx));
                    let r = Rect::new(
                        x,
                        MARGIN,
                        VIRTUAL_WIDTH as f32 - x - MARGIN,
                        p.list_height(entries.len()),
                    );
                    let sel = (!ctx.state.inventory.is_empty()).then_some(*selected);
                    p.list(r, &entries, sel);
                }
                Screen::Slots(list) => list.draw(p, lang, ctx.config),
                Screen::Confirm { text, selected, .. } => {
                    let question = lang.ui(text);
                    let w = p.width(&question).max(160.0) + 2.0 * PAD;
                    // The question takes a line plus the panel's top padding;
                    // the yes/no list starts below that.
                    let top = p.line_h() + PAD;
                    let h = top + p.list_height(2);
                    let r = Rect::new(
                        (VIRTUAL_WIDTH as f32 - w) / 2.0,
                        (VIRTUAL_HEIGHT as f32 - h) / 2.0,
                        w,
                        h,
                    );
                    draw_panel(r);
                    p.text(&question, r.x + PAD, p.baseline(r.y, 0), WHITE);
                    let options = [lang.ui("yes"), lang.ui("no")].map(|s| (s.to_string(), true));
                    let list = Rect::new(r.x, r.y + top, r.w, p.list_height(2));
                    p.list(list, &options, Some(*selected));
                }
                Screen::Message(text) => draw_message(p, text),
            }
        }
    }

    /// Money in the top right corner (one unit per line); play time and
    /// party HP along the bottom.
    fn draw_status(&self, ctx: &MenuCtx) {
        let lang = ctx.texts;
        let p = &self.painter;

        let mut money = vec![(lang.ui("money"), DIM)];
        money.extend(
            lang.money_parts(ctx.state.wallet, ctx.config)
                .into_iter()
                .map(|line| (line, WHITE)),
        );
        let w = money.iter().map(|(l, _)| p.width(l)).fold(0.0, f32::max) + 2.0 * PAD;
        let r = Rect::new(
            VIRTUAL_WIDTH as f32 - MARGIN - w,
            MARGIN,
            w,
            p.list_height(money.len()),
        );
        draw_panel(r);
        for (i, (line, color)) in money.iter().enumerate() {
            p.text(line, r.x + PAD, p.baseline(r.y, i), *color);
        }

        let mut lines = vec![(
            format!(
                "{}: {}",
                lang.ui("play_time"),
                format_time(ctx.state.play_time)
            ),
            WHITE,
        )];
        for id in &ctx.state.party {
            let m = ctx.state.members.get(id).cloned().unwrap_or_default();
            let color = if m.is_down() { DIM } else { WHITE };
            lines.push((
                format!(
                    "{:<8} HP {}/{}  MP {}/{}  Lv {}",
                    lang.character(id),
                    m.hp,
                    m.max_hp,
                    m.mp,
                    m.max_mp,
                    m.level
                ),
                color,
            ));
        }
        let h = p.list_height(lines.len());
        let r = Rect::new(
            MARGIN,
            VIRTUAL_HEIGHT as f32 - MARGIN - h,
            VIRTUAL_WIDTH as f32 - 2.0 * MARGIN,
            h,
        );
        draw_panel(r);
        for (i, (line, color)) in lines.iter().enumerate() {
            p.text(line, r.x + PAD, p.baseline(r.y, i), *color);
        }
    }
}

/// The main list: items, save, load, language, back to title.
fn main_entries(ctx: &MenuCtx) -> Vec<(String, bool)> {
    let lang = ctx.texts;
    MAIN_ENTRIES
        .iter()
        .map(|k| match *k {
            "language" => (language_label(lang, ctx.languages), true),
            _ => (lang.ui(k), *k != "save" || ctx.can_save.is_ok()),
        })
        .collect()
}

/// Wide enough for the longest entry (translations differ in length),
/// never narrower than `MAIN_W`.
fn main_width(p: &Painter, entries: &[(String, bool)]) -> f32 {
    let widest = entries.iter().map(|(l, _)| p.width(l)).fold(0.0, f32::max);
    (widest + 2.0 * PAD + p.indent()).max(MAIN_W).round()
}

/// A centered box with one or more lines of text.
pub fn draw_message(p: &Painter, text: &str) {
    let lines: Vec<&str> = text.lines().collect();
    let w = lines
        .iter()
        .map(|l| p.width(l))
        .fold(160.0, f32::max)
        .min(VIRTUAL_WIDTH as f32 - 2.0 * MARGIN - 2.0 * PAD)
        + 2.0 * PAD;
    let h = p.list_height(lines.len());
    let r = Rect::new(
        (VIRTUAL_WIDTH as f32 - w) / 2.0,
        (VIRTUAL_HEIGHT as f32 - h) / 2.0,
        w,
        h,
    );
    draw_panel(r);
    for (i, line) in lines.iter().enumerate() {
        p.text(line, r.x + PAD, p.baseline(r.y, i), WHITE);
    }
}

/// The locale after `current` in the list, wrapping around.
pub fn next_language(languages: &[(String, String)], current: &str) -> Option<String> {
    if languages.len() < 2 {
        return None;
    }
    let i = languages
        .iter()
        .position(|(l, _)| l == current)
        .unwrap_or(0);
    Some(languages[(i + 1) % languages.len()].0.clone())
}

/// `Dil: Türkçe`
pub fn language_label(texts: &Texts, languages: &[(String, String)]) -> String {
    let name = languages
        .iter()
        .find(|(l, _)| *l == texts.locale)
        .map_or(texts.locale.as_str(), |(_, n)| n.as_str());
    format!("{}: {name}", texts.ui("language"))
}
