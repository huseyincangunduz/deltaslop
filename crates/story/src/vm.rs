//! The interpreter (DESIGN.md §2.2, §2.3, §6.6).
//!
//! The VM walks the syntax tree and **produces commands**; the engine
//! carries them out and answers. A script pauses on commands that take time
//! (`say`, `menu`, `move`, `fade`) and on `wait`, and continues once the
//! engine replies, so it runs like a coroutine across frames.
//!
//! Scripts run on two channels:
//! - **main**: one script at a time, others wait in a FIFO queue;
//! - **ambient**: any number in parallel; commands that wait for the player
//!   are not allowed there.
//!
//! Errors never crash the game: they are logged with `file:line:col` and the
//! script that hit them stops.

use std::collections::{HashMap, HashSet, VecDeque};

use data::{Dir, GameState, SavePolicy, Value};

use crate::ast::*;
use crate::eval::{eval, ObjectRef, Scope};
use crate::parser::parse_expr;

pub type ThreadId = u32;

#[derive(Debug, Clone, PartialEq)]
pub struct MenuChoice {
    pub text: String,
    pub line_id: Option<String>,
}

/// Something the engine must do.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Waits for [`Reply::Done`] once the player has read it.
    Say {
        speaker: String,
        text: String,
        line_id: Option<String>,
    },
    /// Waits for [`Reply::Choice`].
    Menu(Vec<MenuChoice>),
    Show {
        who: String,
        kind: ShowKind,
        emotion: String,
    },
    Hide(String),
    Teleport {
        room: String,
        spawn: String,
    },
    /// Waits for [`Reply::Done`] when the walk is over.
    Move {
        who: String,
        target: MoveTarget,
    },
    Face {
        who: String,
        dir: Dir,
    },
    /// Waits for [`Reply::Done`] when the fade is over.
    Fade {
        out: bool,
        secs: f32,
    },
    LockInput(bool),
    /// `save_point`: open the save slot menu. Waits for [`Reply::Done`]
    /// when the menu is closed.
    SaveMenu,
    /// `autosave`: write the autosave slot now (if saving is not disabled).
    Autosave,
    /// `music <id>`: loop this music (no restart if it already plays).
    Music(String),
    /// `stop music [secs]`: stop, fading out over `secs` (0 = at once).
    StopMusic(f32),
    /// `sfx <id>`: play a sound effect once. Does not wait.
    Sfx(String),
    /// The main-channel script ended: close the dialogue box, clear portraits.
    MainFinished,
}

impl Command {
    fn waits(&self) -> bool {
        matches!(
            self,
            Command::Say { .. }
                | Command::Menu(_)
                | Command::Move { .. }
                | Command::Fade { .. }
                | Command::SaveMenu
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub thread: ThreadId,
    pub command: Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Done,
    Choice(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Main,
    Ambient,
}

/// Steps one script may run in one frame without pausing. Guards against
/// `label a: jump a` freezing the game.
const STEP_BUDGET: usize = 10_000;

#[derive(Debug, Clone)]
enum Wait {
    No,
    Timer(f32),
    Engine,
    Menu(Vec<BlockId>),
}

/// One `call` level: a stack of blocks being executed and the next
/// statement index in each.
#[derive(Debug, Clone)]
struct Frame {
    cursors: Vec<(BlockId, usize)>,
}

#[derive(Debug, Clone)]
struct Thread {
    id: ThreadId,
    channel: Channel,
    /// Label the thread was started with (used by `ambient stop`).
    label: String,
    frames: Vec<Frame>,
    wait: Wait,
    object: Option<ObjectRef>,
}

pub struct Vm {
    program: Program,
    threads: Vec<Thread>,
    main_queue: VecDeque<(String, Option<ObjectRef>)>,
    next_id: ThreadId,
    /// `game.ron` emotions, for warnings about typos.
    emotions: Vec<String>,
    /// `#line` id → text in the active language. `None` while the source
    /// language is active: scripts are shown as written.
    translations: Option<HashMap<String, String>>,
    /// Lines already warned about (untranslated), so each warns once.
    warned: HashSet<String>,
}

impl Vm {
    pub fn new(program: Program, emotions: Vec<String>) -> Self {
        Self {
            program,
            threads: Vec::new(),
            main_queue: VecDeque::new(),
            next_id: 1,
            emotions,
            translations: None,
            warned: HashSet::new(),
        }
    }

    /// Sets the active language's table (`None` = the source language).
    /// Lines shown from now on use it; a line already on screen stays.
    pub fn set_translations(&mut self, table: Option<HashMap<String, String>>) {
        self.translations = table;
        self.warned.clear();
    }

    /// Replaces the program (hot reload). Every running script is stopped.
    pub fn set_program(&mut self, program: Program) {
        self.program = program;
        self.threads.clear();
        self.main_queue.clear();
    }

    pub fn program(&self) -> &Program {
        &self.program
    }

    pub fn has_label(&self, label: &str) -> bool {
        self.program.labels.contains_key(label)
    }

    /// Queues a label on the main channel. Unknown labels are logged and ignored.
    pub fn queue_main(&mut self, label: &str, object: Option<ObjectRef>) {
        if self.check_label(label) {
            self.main_queue.push_back((label.to_string(), object));
        }
    }

    /// True while a main-channel script runs or waits in the queue.
    pub fn main_busy(&self) -> bool {
        !self.main_queue.is_empty() || self.threads.iter().any(|t| t.channel == Channel::Main)
    }

    pub fn start_ambient(&mut self, label: &str, object: Option<ObjectRef>) {
        if self.check_label(label) {
            self.spawn(Channel::Ambient, label, object);
        }
    }

    pub fn stop_ambient(&mut self, label: &str) {
        self.threads
            .retain(|t| !(t.channel == Channel::Ambient && t.label == label));
    }

    /// Stops every ambient script (room change).
    pub fn stop_all_ambient(&mut self) {
        self.threads.retain(|t| t.channel != Channel::Ambient);
    }

    /// Answers a command the thread is waiting on.
    pub fn reply(&mut self, thread: ThreadId, reply: Reply) {
        let Some(t) = self.threads.iter_mut().find(|t| t.id == thread) else {
            return; // Thread was stopped meanwhile.
        };
        match (std::mem::replace(&mut t.wait, Wait::No), reply) {
            (Wait::Menu(blocks), Reply::Choice(i)) => match (blocks.get(i), t.frames.last_mut()) {
                (Some(&b), Some(frame)) => frame.cursors.push((b, 0)),
                _ => log::warn!("menü seçimi {i} geçersiz / invalid menu choice"),
            },
            (Wait::Engine, Reply::Done) => {}
            (other, reply) => {
                log::warn!("beklenmeyen cevap {reply:?} / unexpected reply");
                t.wait = other;
            }
        }
    }

    /// Runs all scripts for one frame and returns what the engine must do.
    pub fn update(&mut self, state: &mut GameState, dt: f32) -> Vec<Request> {
        let mut out = Vec::new();

        if !self.threads.iter().any(|t| t.channel == Channel::Main) {
            if let Some((label, object)) = self.main_queue.pop_front() {
                self.spawn(Channel::Main, &label, object);
            }
        }

        let mut started_ambient = Vec::new();
        let mut stopped_ambient = Vec::new();
        for t in &mut self.threads {
            if let Wait::Timer(left) = &mut t.wait {
                *left -= dt;
                if *left > 0.0 {
                    continue;
                }
                t.wait = Wait::No;
            }
            if !matches!(t.wait, Wait::No) {
                continue;
            }
            let mut ctx = Exec {
                program: &self.program,
                state,
                out: &mut out,
                emotions: &self.emotions,
                translations: self.translations.as_ref(),
                warned: &mut self.warned,
                started_ambient: &mut started_ambient,
                stopped_ambient: &mut stopped_ambient,
            };
            ctx.run(t);
        }

        // Remove finished threads; tell the engine when the main one ends.
        self.threads.retain(|t| {
            let done = t.frames.is_empty() && matches!(t.wait, Wait::No);
            if done && t.channel == Channel::Main {
                out.push(Request {
                    thread: t.id,
                    command: Command::MainFinished,
                });
            }
            !done
        });
        for label in stopped_ambient {
            self.stop_ambient(&label);
        }
        for label in started_ambient {
            self.start_ambient(&label, None);
        }
        out
    }

    fn check_label(&self, label: &str) -> bool {
        let ok = self.has_label(label);
        if !ok {
            log::warn!("tanımsız label '{label}' / unknown label");
        }
        ok
    }

    fn spawn(&mut self, channel: Channel, label: &str, object: Option<ObjectRef>) {
        let Some(l) = self.program.labels.get(label) else {
            return;
        };
        let id = self.next_id;
        self.next_id += 1;
        self.threads.push(Thread {
            id,
            channel,
            label: label.to_string(),
            frames: vec![Frame {
                cursors: vec![(l.block, 0)],
            }],
            wait: Wait::No,
            object,
        });
    }
}

/// Everything one thread needs while it runs. Grouping the borrows in a
/// struct lets the thread (borrowed separately from `Vm::threads`) run
/// against the program and the state at the same time.
struct Exec<'a> {
    program: &'a Program,
    state: &'a mut GameState,
    out: &'a mut Vec<Request>,
    emotions: &'a [String],
    translations: Option<&'a HashMap<String, String>>,
    warned: &'a mut HashSet<String>,
    started_ambient: &'a mut Vec<String>,
    stopped_ambient: &'a mut Vec<String>,
}

impl Exec<'_> {
    fn run(&mut self, t: &mut Thread) {
        for _ in 0..STEP_BUDGET {
            if !matches!(t.wait, Wait::No) {
                return;
            }
            let Some(frame) = t.frames.last_mut() else {
                return; // Finished.
            };
            let Some((block, idx)) = frame.cursors.last_mut() else {
                // Label or called label ran to its end: return to the caller.
                t.frames.pop();
                continue;
            };
            let Some(stmt) = self.program.blocks[*block].get(*idx) else {
                frame.cursors.pop();
                continue;
            };
            *idx += 1;
            if let Err(msg) = self.exec(t, stmt) {
                log::error!("{}: {msg}", self.program.locate(stmt.pos));
                t.frames.clear();
                t.wait = Wait::No;
                return;
            }
        }
        log::error!(
            "script '{}' bir karede {STEP_BUDGET} adımı aştı, durduruldu (bekleme olmadan sonsuz döngü?) / \
             exceeded {STEP_BUDGET} steps in one frame, stopped (endless loop without a wait?)",
            t.label
        );
        t.frames.clear();
    }

    fn emit(&mut self, t: &mut Thread, command: Command) {
        if command.waits() {
            t.wait = Wait::Engine;
        }
        self.out.push(Request {
            thread: t.id,
            command,
        });
    }

    fn warn(&self, stmt: &Stmt, msg: &str) {
        log::warn!("{}: {msg}", self.program.locate(stmt.pos));
    }

    fn not_yet(&self, stmt: &Stmt, what: &str, milestone: &str) {
        self.warn(
            stmt,
            &format!(
                "'{what}' henüz desteklenmiyor ({milestone}), atlandı / not supported yet, skipped"
            ),
        );
    }

    fn eval(&self, t: &Thread, expr: &Expr) -> Result<Value, String> {
        eval(
            expr,
            &Scope {
                state: self.state,
                object: t.object.as_ref(),
            },
        )
    }

    /// The text to show for a line: its translation if the active language
    /// has one, otherwise the source text (with a one-time warning in debug
    /// builds). Empty translations count as missing.
    fn localize(&mut self, stmt: &Stmt, text: &str, line_id: Option<&String>) -> String {
        let Some(table) = self.translations else {
            return text.to_string();
        };
        if let Some(t) = line_id
            .and_then(|id| table.get(id))
            .filter(|t| !t.is_empty())
        {
            return t.clone();
        }
        let key = line_id
            .cloned()
            .unwrap_or_else(|| self.program.locate(stmt.pos));
        if cfg!(debug_assertions) && self.warned.insert(key.clone()) {
            let why = if line_id.is_some() {
                format!("'{key}' için çeviri yok / no translation for '{key}'")
            } else {
                "#line id'si yok, çevrilemez (deltaslop lang-extract) / no #line id, cannot be translated"
                    .to_string()
            };
            self.warn(stmt, &why);
        }
        text.to_string()
    }

    /// Replaces `{var:path}` in text with the value of `path`.
    fn interpolate(&self, t: &Thread, stmt: &Stmt, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(start) = rest.find("{var:") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 5..];
            let Some(end) = after.find('}') else {
                out.push_str(&rest[start..]);
                return out;
            };
            let path = &after[..end];
            match parse_expr(self.program.file_name(stmt.pos), path)
                .map_err(|e| e.message)
                .and_then(|e| self.eval(t, &e))
            {
                Ok(v) => out.push_str(&v.to_string()),
                Err(e) => self.warn(stmt, &format!("{{var:{path}}}: {e}")),
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        out
    }

    fn exec(&mut self, t: &mut Thread, stmt: &Stmt) -> Result<(), String> {
        let ambient = t.channel == Channel::Ambient;
        let forbidden = |what: &str| {
            format!(
                "'{what}' ambiyans kanalında kullanılamaz (oyuncuyu bekletir) / \
                 not allowed on the ambient channel"
            )
        };

        match &stmt.kind {
            // ---- Flow ----
            StmtKind::Jump(label) => {
                let l = self.label(label)?;
                if let Some(frame) = t.frames.last_mut() {
                    frame.cursors = vec![(l, 0)];
                }
            }
            StmtKind::Call(label) => {
                let l = self.label(label)?;
                t.frames.push(Frame {
                    cursors: vec![(l, 0)],
                });
            }
            StmtKind::Return => {
                t.frames.pop();
            }
            StmtKind::End => t.frames.clear(),
            StmtKind::If {
                branches,
                else_block,
            } => {
                let mut chosen = *else_block;
                for (cond, block) in branches {
                    if self.eval(t, cond)?.truthy() {
                        chosen = Some(*block);
                        break;
                    }
                }
                if let (Some(b), Some(frame)) = (chosen, t.frames.last_mut()) {
                    frame.cursors.push((b, 0));
                }
            }
            StmtKind::Menu(choices) => {
                if ambient {
                    self.warn(stmt, &forbidden("menu"));
                    return Ok(());
                }
                let shown = choices
                    .iter()
                    .map(|c| {
                        let text = self.localize(stmt, &c.text, c.line_id.as_ref());
                        MenuChoice {
                            text: self.interpolate(t, stmt, &text),
                            line_id: c.line_id.clone(),
                        }
                    })
                    .collect();
                self.out.push(Request {
                    thread: t.id,
                    command: Command::Menu(shown),
                });
                t.wait = Wait::Menu(choices.iter().map(|c| c.block).collect());
            }
            StmtKind::Wait(secs) => t.wait = Wait::Timer(*secs),

            // ---- Variables ----
            StmtKind::Set { target, value } => {
                let v = self.eval(t, value)?;
                match target.as_slice() {
                    [scope, name] if scope == "flags" => {
                        self.state.flags.insert(name.clone(), v);
                    }
                    [scope, field] if scope == "room" => {
                        let Some(obj) = &t.object else {
                            return Err("room.* yalnızca bir objeden başlatılan scriptlerde kullanılabilir / \
                                        room.* only works in scripts started from an object"
                                .into());
                        };
                        self.state.set_room_value(&obj.room, &obj.object, field, v);
                    }
                    _ => unreachable!("parser only allows flags.x and room.x"),
                }
            }
            StmtKind::Emotion { who, emotion } => {
                if !self.emotions.is_empty() && !self.emotions.contains(emotion) {
                    self.warn(stmt, &format!("'{emotion}' game.ron emotions listesinde yok / not in game.ron emotions"));
                }
                self.state.member_mut(who).emotion = emotion.clone();
            }

            // ---- Dialogue ----
            StmtKind::Say {
                speaker,
                text,
                line_id,
            } => {
                if ambient {
                    self.warn(stmt, &forbidden("konuşma / say"));
                    return Ok(());
                }
                let text = self.localize(stmt, text, line_id.as_ref());
                let text = self.interpolate(t, stmt, &text);
                self.emit(
                    t,
                    Command::Say {
                        speaker: speaker.clone(),
                        text,
                        line_id: line_id.clone(),
                    },
                );
            }
            StmtKind::Show { who, kind, emotion } => self.emit(
                t,
                Command::Show {
                    who: who.clone(),
                    kind: *kind,
                    emotion: emotion.clone(),
                },
            ),
            StmtKind::Hide(who) => self.emit(t, Command::Hide(who.clone())),
            StmtKind::Novel(_) => {
                if ambient {
                    self.warn(stmt, &forbidden("novel"));
                } else {
                    self.not_yet(stmt, "novel", "M6");
                }
            }
            StmtKind::Bg(_) => self.not_yet(stmt, "bg", "M6"),

            // ---- World ----
            StmtKind::Teleport { room, spawn } => {
                if ambient {
                    self.warn(stmt, &forbidden("teleport"));
                    return Ok(());
                }
                self.emit(
                    t,
                    Command::Teleport {
                        room: room.clone(),
                        spawn: spawn.clone(),
                    },
                );
            }
            StmtKind::Move { who, target } => self.emit(
                t,
                Command::Move {
                    who: who.clone(),
                    target: target.clone(),
                },
            ),
            StmtKind::Face { who, dir } => self.emit(
                t,
                Command::Face {
                    who: who.clone(),
                    dir: *dir,
                },
            ),
            StmtKind::Camera(_) => {
                self.not_yet(stmt, "camera", "tasarımda tanımsız / not designed yet")
            }
            StmtKind::Fade { out, secs } => self.emit(
                t,
                Command::Fade {
                    out: *out,
                    secs: *secs,
                },
            ),
            StmtKind::LockInput(lock) => {
                if ambient {
                    self.warn(stmt, &forbidden("lock_input"));
                    return Ok(());
                }
                self.emit(t, Command::LockInput(*lock));
            }

            // ---- Party ----
            StmtKind::Join(who) => {
                if !self.state.join(who) {
                    self.warn(
                        stmt,
                        &format!("'{who}' zaten partide / already in the party"),
                    );
                }
            }
            StmtKind::Leave(who) => {
                if self.state.party.len() == 1 && self.state.party[0] == *who {
                    self.warn(stmt, "parti boş kalamaz / the party cannot be empty");
                } else if !self.state.leave(who) {
                    self.warn(stmt, &format!("'{who}' partide değil / not in the party"));
                }
            }
            StmtKind::Leader(who) => {
                if !self.state.set_leader(who) {
                    self.warn(stmt, &format!("'{who}' partide değil / not in the party"));
                }
            }
            StmtKind::Outfit { who, outfit } => self.state.member_mut(who).outfit = outfit.clone(),
            StmtKind::Heal(who) => {
                if who == "party" {
                    self.state.heal_party();
                } else {
                    self.state.member_mut(who);
                    self.state.heal(who);
                }
            }

            // ---- Items / money ----
            StmtKind::GiveItem { id, count } => self.state.give_item(id, *count),
            StmtKind::TakeItem { id, count } => {
                let taken = self.state.take_item(id, *count);
                if taken < *count {
                    self.warn(
                        stmt,
                        &format!("'{id}' için {count} istendi, {taken} vardı / only had {taken}"),
                    );
                }
            }
            StmtKind::GiveMoney(n) => self.state.wallet = self.state.wallet.saturating_add(*n),
            StmtKind::TakeMoney(n) => {
                let taken = self.state.take_money(*n);
                if taken < *n {
                    self.warn(
                        stmt,
                        &format!("{n} para istendi, {taken} vardı / only had {taken}"),
                    );
                }
            }
            StmtKind::GiveExp { amount, who } => {
                if self.state.give_exp(*amount, who.as_deref()).is_empty() {
                    self.warn(
                        stmt,
                        "EXP alacak kimse yok (herkes düşmüş) / nobody can receive EXP (everyone is down)",
                    );
                }
            }

            // ---- Ambient ----
            StmtKind::Ambient { start, label } => {
                self.label(label)?;
                if *start {
                    self.started_ambient.push(label.clone());
                } else {
                    self.stopped_ambient.push(label.clone());
                }
            }

            // ---- Saving ----
            StmtKind::SavePoint => {
                if ambient {
                    self.warn(stmt, &forbidden("save_point"));
                    return Ok(());
                }
                self.emit(t, Command::SaveMenu);
            }
            StmtKind::SaveMode(mode) => match SavePolicy::parse(mode) {
                Some(policy) => self.state.save_policy = policy,
                None => unreachable!("parser only allows known save modes"),
            },
            StmtKind::Autosave => self.emit(t, Command::Autosave),

            // ---- Later milestones ----
            // ---- Audio (allowed on the ambient channel: nothing waits) ----
            StmtKind::Music(id) => self.emit(t, Command::Music(id.clone())),
            StmtKind::Sfx(id) => self.emit(t, Command::Sfx(id.clone())),
            StmtKind::StopMusic(secs) => {
                self.emit(t, Command::StopMusic(secs.unwrap_or(0.0).max(0.0)))
            }
            StmtKind::Battle { .. } => {
                if ambient {
                    self.warn(stmt, &forbidden("battle"));
                } else {
                    self.not_yet(stmt, "battle", "M7");
                }
            }
            StmtKind::GameOver | StmtKind::Credits => self.not_yet(stmt, "game_over/credits", "M6"),
            StmtKind::Emit(_) => self.not_yet(stmt, "emit", "M6"),
        }
        Ok(())
    }

    fn label(&self, name: &str) -> Result<BlockId, String> {
        self.program
            .labels
            .get(name)
            .map(|l| l.block)
            .ok_or_else(|| format!("tanımsız label '{name}' / unknown label"))
    }
}

#[cfg(test)]
#[path = "vm_tests.rs"]
mod tests;
