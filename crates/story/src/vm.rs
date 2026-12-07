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
use crate::error::ScriptError;
use crate::eval::{eval, ObjectRef, Scope};
use crate::parser::{parse_expr, parse_file};

pub type ThreadId = u32;

/// A text pipe: `{var:money|money}` runs the `money` pipe on the value.
/// `Box<dyn Fn>` is a closure stored on the heap behind a pointer, so
/// pipes of different closure types fit in one map; the engine registers
/// them (the story crate knows nothing about money formatting or fonts).
/// `None` means the pipe cannot handle that value.
pub type Pipe = Box<dyn Fn(&Value) -> Option<String>>;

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
    /// A `novel:` block starts: show the full-screen scene.
    NovelBegin,
    /// The `novel:` block ended (or was left with `jump`/`end`).
    NovelEnd,
    /// `bg <name>`: background of the novel scene.
    Bg(String),
    /// `battle <encounter> [music <id>]`: start a fight. Waits for
    /// [`Reply::Battle`]; `music: None` means the encounter's own music.
    Battle {
        encounter: String,
        music: Option<String>,
    },
    /// Show the engine's default game over screen. Sent when `game_over`
    /// runs and there is no `on game_over` hook, or from inside that hook.
    GameOver,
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
    Battle(BattleOutcome),
}

/// How a battle ended (COMBAT.md §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleOutcome {
    Win,
    Lose,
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
    /// `on win:` / `on lose:` blocks of a running `battle`.
    Battle {
        on_win: Option<BlockId>,
        on_lose: Option<BlockId>,
    },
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
    /// Event name when the thread runs an `on <event>:` hook.
    hook: Option<String>,
    /// Where the open `novel:` block sits, while one is open.
    novel: Option<NovelMark>,
}

/// Position of a `novel:` block in a thread: frame index, cursor index and
/// the block. When that cursor is gone, the block has ended.
#[derive(Debug, Clone, Copy)]
struct NovelMark {
    frame: usize,
    cursor: usize,
    block: BlockId,
}

/// A script waiting to start on the main channel.
#[derive(Debug, Clone)]
struct Start {
    /// Label name, or `on <event>` for hooks (for logs and `ambient stop`).
    name: String,
    block: BlockId,
    object: Option<ObjectRef>,
    hook: Option<String>,
}

pub struct Vm {
    program: Program,
    threads: Vec<Thread>,
    main_queue: VecDeque<Start>,
    next_id: ThreadId,
    /// `game.ron` emotions, for warnings about typos.
    emotions: Vec<String>,
    /// `#line` id → text in the active language. `None` while the source
    /// language is active: scripts are shown as written.
    translations: Option<HashMap<String, String>>,
    /// Lines already warned about (untranslated), so each warns once.
    warned: HashSet<String>,
    /// A battle was lost without an `on lose:` block: game over on the
    /// next update.
    lost_battle: Option<GameOverBy>,
    /// Text pipes by name, see [`Pipe`].
    pipes: HashMap<String, Pipe>,
    /// Money units (`game.ron`): id → worth in the smallest unit.
    currency: HashMap<String, u64>,
    /// Lines run from the debug console so far; names their labels.
    console_runs: u32,
}

/// File name console lines are parsed under (shows up in error messages).
pub const CONSOLE_FILE: &str = "konsol";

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
            lost_battle: None,
            pipes: HashMap::new(),
            currency: HashMap::new(),
            console_runs: 0,
        }
    }

    /// Debug console (DESIGN.md §10): runs one line of script on the main
    /// channel, exactly as if it were written in a label, e.g.
    /// `set flags.x = 1`, `jump bahce_giris`, `give item elma 2`,
    /// `teleport ev kapi`, `battle haydut`. It waits in the main queue
    /// like any script. A line that does not parse, or names an unknown
    /// label, is returned as an error and nothing runs.
    pub fn run_line(&mut self, line: &str) -> Result<(), ScriptError> {
        let line = line.trim();
        self.console_runs += 1;
        let label = format!("__konsol_{}", self.console_runs);
        // The line goes inside a label, one indent deep (4 spaces).
        const INDENT: usize = 4;
        let src = format!("label {label}:\n{}{line}\n", " ".repeat(INDENT));
        let fix = |mut e: ScriptError| {
            // Point at the typed line, not the wrapper around it.
            e.line = 1;
            e.col = e.col.saturating_sub(INDENT).max(1);
            e
        };
        parse_file(&mut self.program, CONSOLE_FILE, &src).map_err(fix)?;
        let block = self.program.labels[&label].block;
        for stmt in &self.program.blocks[block] {
            let target = match &stmt.kind {
                StmtKind::Jump(l) | StmtKind::Call(l) => Some(l),
                StmtKind::Ambient { label, .. } => Some(label),
                _ => None,
            };
            if let Some(t) = target.filter(|t| !self.program.labels.contains_key(*t)) {
                let e = ScriptError::new(
                    CONSOLE_FILE,
                    1,
                    stmt.pos.col.saturating_sub(INDENT).max(1),
                    format!("tanımsız label '{t}' / unknown label"),
                );
                self.program.labels.remove(&label);
                return Err(e);
            }
        }
        self.queue_main(&label, None);
        Ok(())
    }

    /// Adds or replaces the text pipe `name` (`{var:x|name}`).
    pub fn set_pipe(&mut self, name: &str, pipe: Pipe) {
        self.pipes.insert(name.to_string(), pipe);
    }

    /// Money units for `give/take money <n> <unit>`: (id, worth).
    pub fn set_currency(&mut self, units: impl IntoIterator<Item = (String, u64)>) {
        self.currency = units.into_iter().collect();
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
            let block = self.program.labels[label].block;
            self.main_queue.push_back(Start {
                name: label.to_string(),
                block,
                object,
                hook: None,
            });
        }
    }

    /// Queues every `on <event> [arg]:` hook that matches, in file order:
    /// hooks without an argument match any `arg`. Returns how many.
    pub fn run_hooks(&mut self, event: &str, arg: Option<&str>) -> usize {
        let matching: Vec<Start> = self
            .program
            .hooks
            .iter()
            .filter(|h| h.event == event && (h.arg.is_none() || h.arg.as_deref() == arg))
            .map(|h| Start {
                name: format!("on {event}"),
                block: h.block,
                object: None,
                hook: Some(event.to_string()),
            })
            .collect();
        let n = matching.len();
        self.main_queue.extend(matching);
        n
    }

    pub fn has_hook(&self, event: &str) -> bool {
        self.program.hooks.iter().any(|h| h.event == event)
    }

    /// True while a main-channel script runs or waits in the queue.
    pub fn main_busy(&self) -> bool {
        !self.main_queue.is_empty() || self.threads.iter().any(|t| t.channel == Channel::Main)
    }

    pub fn start_ambient(&mut self, label: &str, object: Option<ObjectRef>) {
        if self.check_label(label) {
            let block = self.program.labels[label].block;
            let start = Start {
                name: label.to_string(),
                block,
                object,
                hook: None,
            };
            self.spawn(Channel::Ambient, start);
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
            (Wait::Battle { on_win, on_lose }, Reply::Battle(outcome)) => {
                let block = match outcome {
                    BattleOutcome::Win => on_win,
                    BattleOutcome::Lose => on_lose,
                };
                match (block, t.frames.last_mut()) {
                    (Some(b), Some(frame)) => frame.cursors.push((b, 0)),
                    (Some(_), None) => {}
                    // Winning without `on win:` just goes on with the script.
                    (None, _) if outcome == BattleOutcome::Win => {}
                    // Losing without `on lose:` is a game over (DESIGN.md §9).
                    (None, _) => {
                        t.frames.clear();
                        self.lost_battle = Some(GameOverBy {
                            id: t.id,
                            from_hook: t.hook.as_deref() == Some("game_over"),
                        });
                    }
                }
            }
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
            if let Some(start) = self.main_queue.pop_front() {
                self.spawn(Channel::Main, start);
            }
        }

        let mut started_ambient = Vec::new();
        let mut stopped_ambient = Vec::new();
        let mut emitted = Vec::new();
        let mut game_over = self.lost_battle.take();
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
                emitted: &mut emitted,
                game_over: &mut game_over,
                pipes: &self.pipes,
                currency: &self.currency,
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
        for event in emitted {
            if self.run_hooks(&event, None) == 0 {
                log::info!("emit {event}: 'on {event}:' kancası yok / no hook");
            }
        }
        // `game_over`: queued scripts are dropped. The `on game_over` hook
        // replaces the default screen, unless `game_over` ran inside it.
        if let Some(thread) = game_over {
            self.main_queue.clear();
            if thread.from_hook || self.run_hooks("game_over", None) == 0 {
                out.push(Request {
                    thread: thread.id,
                    command: Command::GameOver,
                });
            }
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

    fn spawn(&mut self, channel: Channel, start: Start) {
        let id = self.next_id;
        self.next_id += 1;
        self.threads.push(Thread {
            id,
            channel,
            label: start.name,
            frames: vec![Frame {
                cursors: vec![(start.block, 0)],
            }],
            wait: Wait::No,
            object: start.object,
            hook: start.hook,
            novel: None,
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
    /// `emit <event>`: hooks to queue after this frame.
    emitted: &'a mut Vec<String>,
    /// Set by `game_over`.
    game_over: &'a mut Option<GameOverBy>,
    pipes: &'a HashMap<String, Pipe>,
    currency: &'a HashMap<String, u64>,
}

/// The thread that ran `game_over`.
#[derive(Debug, Clone, Copy)]
struct GameOverBy {
    id: ThreadId,
    from_hook: bool,
}

impl Exec<'_> {
    fn run(&mut self, t: &mut Thread) {
        for _ in 0..STEP_BUDGET {
            if !matches!(t.wait, Wait::No) {
                return;
            }
            self.check_novel(t);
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
                self.check_novel(t);
                return;
            }
        }
        log::error!(
            "script '{}' bir karede {STEP_BUDGET} adımı aştı, durduruldu (bekleme olmadan sonsuz döngü?) / \
             exceeded {STEP_BUDGET} steps in one frame, stopped (endless loop without a wait?)",
            t.label
        );
        t.frames.clear();
        self.check_novel(t);
    }

    /// Sends `NovelEnd` once the thread's `novel:` block is no longer being
    /// executed: it ran to its end, or `jump`/`end`/an error left it.
    /// A `call` from inside the block keeps it open.
    fn check_novel(&mut self, t: &mut Thread) {
        let Some(m) = t.novel else {
            return;
        };
        let open = t
            .frames
            .get(m.frame)
            .and_then(|f| f.cursors.get(m.cursor))
            .is_some_and(|c| c.0 == m.block);
        if !open {
            t.novel = None;
            self.out.push(Request {
                thread: t.id,
                command: Command::NovelEnd,
            });
        }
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

    /// Replaces `{var:expr}` in text with the value of `expr`, passed
    /// through any pipes after it: `{var:money|money}`. An unknown pipe or
    /// one that cannot handle the value is skipped with a warning.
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
            let mut parts = path.split('|');
            let expr = parts.next().unwrap_or_default();
            match parse_expr(self.program.file_name(stmt.pos), expr)
                .map_err(|e| e.message)
                .and_then(|e| self.eval(t, &e))
            {
                Ok(mut v) => {
                    for name in parts.map(str::trim) {
                        match self.pipes.get(name).map(|pipe| pipe(&v)) {
                            Some(Some(s)) => v = Value::Str(s),
                            Some(None) => self.warn(
                                stmt,
                                &format!("{{var:{path}}}: '{name}' bu değeri biçimlendiremez ({}) / pipe cannot format a {}", v.type_name(), v.type_name()),
                            ),
                            None => self.warn(
                                stmt,
                                &format!("{{var:{path}}}: bilinmeyen pipe '{name}' / unknown pipe"),
                            ),
                        }
                    }
                    out.push_str(&v.to_string());
                }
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
            StmtKind::Show { who, kind, emotion } => {
                // `show x` means a full-body image inside `novel:`, a
                // portrait elsewhere (DESIGN.md §6.2).
                let kind = match kind {
                    ShowKind::Auto if t.novel.is_some() => ShowKind::Fullbody,
                    ShowKind::Auto => ShowKind::Portrait,
                    k => *k,
                };
                self.emit(
                    t,
                    Command::Show {
                        who: who.clone(),
                        kind,
                        emotion: emotion.clone(),
                    },
                )
            }
            StmtKind::Hide(who) => self.emit(t, Command::Hide(who.clone())),
            StmtKind::Novel(block) => {
                if ambient {
                    self.warn(stmt, &forbidden("novel"));
                    return Ok(());
                }
                let Some(frame) = t.frames.last_mut() else {
                    return Ok(());
                };
                frame.cursors.push((*block, 0));
                // A `novel:` inside a `novel:` just continues the same scene.
                if t.novel.is_none() {
                    t.novel = Some(NovelMark {
                        frame: t.frames.len() - 1,
                        cursor: t.frames[t.frames.len() - 1].cursors.len() - 1,
                        block: *block,
                    });
                    self.emit(t, Command::NovelBegin);
                }
            }
            StmtKind::Bg(name) => self.emit(t, Command::Bg(name.clone())),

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
            StmtKind::GiveMoney { amount, unit } => {
                let n = self.in_smallest_unit(stmt, *amount, unit.as_deref());
                self.state.wallet = self.state.wallet.saturating_add(n);
            }
            StmtKind::TakeMoney { amount, unit } => {
                let n = self.in_smallest_unit(stmt, *amount, unit.as_deref());
                let taken = self.state.take_money(n);
                if taken < n {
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
            StmtKind::Battle {
                encounter,
                music,
                on_win,
                on_lose,
            } => {
                if ambient {
                    self.warn(stmt, &forbidden("battle"));
                    return Ok(());
                }
                self.out.push(Request {
                    thread: t.id,
                    command: Command::Battle {
                        encounter: encounter.clone(),
                        music: music.clone(),
                    },
                });
                t.wait = Wait::Battle {
                    on_win: *on_win,
                    on_lose: *on_lose,
                };
            }
            StmtKind::GameOver => {
                if ambient {
                    self.warn(stmt, &forbidden("game_over"));
                    return Ok(());
                }
                // Ends this script; `Vm::update` decides hook or screen.
                t.frames.clear();
                *self.game_over = Some(GameOverBy {
                    id: t.id,
                    from_hook: t.hook.as_deref() == Some("game_over"),
                });
            }
            StmtKind::Credits => {
                self.not_yet(stmt, "credits", "tasarımda tanımsız / not designed yet")
            }
            StmtKind::Emit(event) => self.emitted.push(event.clone()),
        }
        Ok(())
    }

    /// `25 altın` → 250 if an altın is worth 10. An unknown unit counts as
    /// the smallest one, with a warning.
    fn in_smallest_unit(&self, stmt: &Stmt, amount: u64, unit: Option<&str>) -> u64 {
        let Some(unit) = unit else {
            return amount;
        };
        match self.currency.get(unit) {
            Some(&worth) => amount.saturating_mul(worth),
            None => {
                self.warn(
                    stmt,
                    &format!(
                        "'{unit}' game.ron'daki para birimlerinden biri değil, en küçük birim sayıldı / \
                         not a currency in game.ron, counted as the smallest unit"
                    ),
                );
                amount
            }
        }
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
