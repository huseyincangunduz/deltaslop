//! The game loop's brain: owns the state, the interpreter and the modes,
//! and routes script commands to whoever carries them out.
//!
//! Order inside one frame:
//! 1. the dialogue box takes input and may answer a waiting script;
//! 2. the world updates (player control only when nothing else has it);
//! 3. the screen fade advances;
//! 4. the interpreter runs and its commands are carried out.

use std::path::{Path, PathBuf};

use data::{GameConfig, GameState};
use macroquad::prelude::*;
use story::ast::ShowKind;
use story::{Command, Reply, ThreadId, Vm};

use crate::dialogue::DialogueBox;
use crate::input::{Action, InputState};
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::world::{Explore, WorldEvent};

/// Script-controlled black overlay (`fade out` / `fade in`).
#[derive(Default)]
struct ScreenFade {
    alpha: f32,
    anim: Option<FadeAnim>,
}

struct FadeAnim {
    thread: ThreadId,
    from: f32,
    to: f32,
    t: f32,
    secs: f32,
}

pub struct Game {
    game_dir: PathBuf,
    config: GameConfig,
    state: GameState,
    vm: Vm,
    explore: Explore,
    dialogue: DialogueBox,
    fade: ScreenFade,
    input_locked: bool,
    pub show_debug: bool,
}

impl Game {
    pub fn new(game_dir: &Path, config: GameConfig) -> Self {
        let mut state = GameState {
            party: if config.party.is_empty() {
                log::warn!("game.ron: 'party' boş / party is empty, using a placeholder");
                vec!["player".to_string()]
            } else {
                config.party.clone()
            },
            lang: config.source_lang.clone(),
            ..Default::default()
        };
        let vm = Vm::new(load_scripts(game_dir), config.emotions.clone());
        let explore = Explore::new(game_dir, &config, &mut state);
        let dialogue = DialogueBox::new(
            game_dir,
            load_font(game_dir, &config.font),
            config.text_speed,
        );
        let mut game = Self {
            game_dir: game_dir.to_path_buf(),
            config,
            state,
            vm,
            explore,
            dialogue,
            fade: ScreenFade::default(),
            input_locked: false,
            show_debug: false,
        };
        // The start room's RoomEntered event (on_load, ambient) is waiting.
        let events = game
            .explore
            .update(&InputState::default(), 0.0, false, &mut game.state);
        game.handle_world(events);
        game
    }

    /// F5: reload scripts, room and images. Running scripts are stopped.
    fn reload(&mut self) {
        log::info!("yeniden yükleniyor / reloading");
        self.vm.set_program(load_scripts(&self.game_dir));
        self.explore.reload(&mut self.state);
        self.dialogue.close();
        self.fade = ScreenFade::default();
        self.input_locked = false;
        for (label, object) in self.explore.room_ambient() {
            self.vm.start_ambient(&label, object);
        }
    }

    pub fn update(&mut self, input: &InputState, dt: f32) {
        if input.pressed(Action::DebugOverlay) {
            self.show_debug = !self.show_debug;
        }
        if input.pressed(Action::Reload) {
            self.reload();
        }

        if let Some((thread, reply)) = self.dialogue.update(input, dt) {
            self.vm.reply(thread, reply);
        }

        let control = !self.vm.main_busy()
            && !self.input_locked
            && !self.dialogue.is_active()
            && self.fade.anim.is_none();
        if control && input.pressed(Action::CycleLeader) && self.config.allow_leader_switch {
            self.state.party.rotate_left(1);
        }
        let events = self.explore.update(input, dt, control, &mut self.state);
        self.handle_world(events);

        self.update_fade(dt);

        let requests = self.vm.update(&mut self.state, dt);
        for r in requests {
            self.handle_command(r.thread, r.command);
        }
        self.dialogue.end_frame();
    }

    fn handle_world(&mut self, events: Vec<WorldEvent>) {
        for e in events {
            match e {
                WorldEvent::RunMain { label, object } => self.vm.queue_main(&label, object),
                WorldEvent::RoomEntered { on_load, ambient } => {
                    self.vm.stop_all_ambient();
                    for (label, object) in ambient {
                        self.vm.start_ambient(&label, object);
                    }
                    if let Some(label) = on_load {
                        self.vm.queue_main(&label, None);
                    }
                }
                WorldEvent::MoveDone(thread) => self.vm.reply(thread, Reply::Done),
            }
        }
    }

    fn handle_command(&mut self, thread: ThreadId, command: Command) {
        match command {
            Command::Say { speaker, text, .. } => {
                let name = match speaker.as_str() {
                    "narrator" | "sign" => None,
                    id => Some(display_name(id)),
                };
                self.dialogue.say(thread, &speaker, name, &text);
            }
            Command::Menu(choices) => {
                self.dialogue
                    .menu(thread, choices.into_iter().map(|c| c.text).collect());
            }
            Command::Show { who, kind, emotion } => {
                if kind == ShowKind::Fullbody {
                    log::warn!("show {who} fullbody: boydan görsel M6'da (novel) gelecek / fullbody arrives in M6");
                    return;
                }
                let emotion = if emotion.is_empty() {
                    self.state
                        .members
                        .get(&who)
                        .map_or("neutral".to_string(), |m| m.emotion.clone())
                } else {
                    emotion
                };
                self.dialogue.show_portrait(&who, &emotion);
            }
            Command::Hide(who) => self.dialogue.hide_portrait(&who),
            Command::Teleport { room, spawn } => {
                self.explore.teleport(&room, &spawn);
                // RoomEntered is picked up by the next explore.update.
            }
            Command::Move { who, target } => self.explore.script_move(thread, &who, &target),
            Command::Face { who, dir } => self.explore.face(&who, dir),
            Command::Fade { out, secs } => {
                let to = if out { 1.0 } else { 0.0 };
                if secs <= 0.0 {
                    self.fade.alpha = to;
                    self.vm.reply(thread, Reply::Done);
                } else {
                    self.fade.anim = Some(FadeAnim {
                        thread,
                        from: self.fade.alpha,
                        to,
                        t: 0.0,
                        secs,
                    });
                }
            }
            Command::LockInput(lock) => self.input_locked = lock,
            Command::MainFinished => self.dialogue.close(),
        }
    }

    fn update_fade(&mut self, dt: f32) {
        let Some(anim) = &mut self.fade.anim else {
            return;
        };
        anim.t += dt;
        let k = (anim.t / anim.secs).min(1.0);
        self.fade.alpha = anim.from + (anim.to - anim.from) * k;
        if k >= 1.0 {
            let thread = anim.thread;
            self.fade.anim = None;
            self.vm.reply(thread, Reply::Done);
        }
    }

    /// Draws into the virtual screen.
    pub fn draw(&mut self) {
        self.explore.draw(self.show_debug);
        if self.fade.alpha > 0.0 {
            draw_rectangle(
                0.0,
                0.0,
                VIRTUAL_WIDTH as f32,
                VIRTUAL_HEIGHT as f32,
                Color::new(0.0, 0.0, 0.0, self.fade.alpha),
            );
        }
        // Text stays readable over a black screen, as in a cutscene.
        self.dialogue.draw();
    }

    /// Lines for the F1 overlay.
    pub fn debug_lines(&self) -> Vec<String> {
        let mut lines = self.explore.debug_lines();
        lines.push(format!(
            "money {}  items {:?}",
            self.state.wallet, self.state.inventory
        ));
        lines.push(format!(
            "script {}{}",
            if self.vm.main_busy() {
                "running"
            } else {
                "idle"
            },
            if self.input_locked {
                "  [input locked]"
            } else {
                ""
            }
        ));
        lines
    }
}

/// Until translations (M5): the id with its first letter capitalized.
fn display_name(id: &str) -> String {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Loads every `.story` file under `<game_dir>/story`, in path order.
/// Parse errors are logged; files with errors are skipped.
fn load_scripts(game_dir: &Path) -> story::Program {
    let root = game_dir.join("story");
    let mut paths = Vec::new();
    collect_story_files(&root, &mut paths);
    paths.sort();
    let files: Vec<(String, String)> = paths
        .into_iter()
        .filter_map(|p| {
            let name = p.strip_prefix(game_dir).unwrap_or(&p).display().to_string();
            match std::fs::read_to_string(&p) {
                Ok(src) => Some((name, src)),
                Err(e) => {
                    log::error!("{name}: okunamadı / could not read: {e}");
                    None
                }
            }
        })
        .collect();
    let (program, errors) = story::parse_files(&files);
    for e in errors {
        log::error!("{e}");
    }
    log::info!(
        "{} script dosyası, {} label / story files, labels",
        files.len(),
        program.labels.len()
    );
    program
}

fn collect_story_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_story_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "story") {
            out.push(path);
        }
    }
}

fn load_font(game_dir: &Path, name: &str) -> Option<Font> {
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
    fn display_names() {
        assert_eq!(display_name("ada"), "Ada");
        assert_eq!(display_name("çınar"), "Çınar");
        assert_eq!(display_name(""), "");
    }
}
