//! The game loop's brain: owns the state, the interpreter and the modes,
//! and routes script commands to whoever carries them out.
//!
//! Order inside one frame:
//! 0. if a battle or the menu is open, only that runs (the world is paused);
//! 1. the dialogue box takes input and may answer a waiting script;
//! 2. the world updates (player control only when nothing else has it);
//! 3. the screen fade advances;
//! 4. the interpreter runs and its commands are carried out.

use std::path::{Path, PathBuf};

use data::{CharacterDef, GameState, SaveFile, SavePolicy, Slot};
use macroquad::prelude::*;
use story::ast::ShowKind;
use story::{BattleOutcome, Command, Reply, ThreadId, Vm};

use crate::audio::Audio;
use crate::battle::BattleScene;
use crate::console::{Console, ConsoleEvent, HELP};
use crate::dialogue::DialogueBox;
use crate::game_over::{GameOverAction, GameOverScreen};
use crate::input::{Action, InputState};
use crate::lang::Texts;
use crate::menu::{MenuAction, MenuCtx, MenuStack};
use crate::novel::NovelScene;
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::world::{Explore, StartAt, WorldEvent};
use crate::Shared;

/// Asks the main loop to leave this game.
pub enum GameExit {
    /// Replace the running game with a loaded save.
    Load(Box<SaveFile>),
    ToTitle,
}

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

struct ActiveBattle {
    scene: BattleScene,
    /// The script waiting for the outcome.
    thread: ThreadId,
    /// Music to bring back afterwards.
    music_before: Option<String>,
}

pub struct Game {
    shared: Shared,
    texts: Texts,
    state: GameState,
    /// Open menu (pause menu or save point); the world waits meanwhile.
    menu: Option<MenuStack>,
    vm: Vm,
    explore: Explore,
    dialogue: DialogueBox,
    novel: NovelScene,
    /// The default game over screen; while it is up, nothing else runs.
    game_over: Option<GameOverScreen>,
    /// A running `battle`; the world and the scripts wait meanwhile.
    battle: Option<ActiveBattle>,
    audio: Audio,
    /// Set while a loaded save opens its room: the saved music wins over
    /// the room's `music` property that one time.
    keep_saved_music: bool,
    fade: ScreenFade,
    input_locked: bool,
    pub show_debug: bool,
    /// Debug console; only reachable with dev tools on.
    console: Console,
}

impl Game {
    /// A new game: starting party and room from `game.ron`.
    pub fn new_game(shared: Shared, texts: Texts) -> Self {
        let state = GameState::new_game(&shared.config, &CharacterDef::load_all(&shared.game_dir));
        let start = StartAt::Spawn(shared.config.start_spawn.clone());
        Self::new(shared, texts, state, start, false)
    }

    /// A new game started from the command line in another room and/or
    /// with a label (DESIGN.md §10).
    pub fn new_game_at(shared: Shared, texts: Texts, start: &crate::DevStart) -> Self {
        let config = &shared.config;
        let mut state = GameState::new_game(config, &CharacterDef::load_all(&shared.game_dir));
        let room = start
            .room
            .clone()
            .unwrap_or_else(|| config.start_room.clone());
        // An empty spawn name means "the room's first spawn" (world/mod.rs).
        let spawn = start.spawn.clone().unwrap_or_else(|| {
            let has_start_spawn = data::tiled::load_room(&shared.game_dir, &room)
                .is_ok_and(|r| r.spawn(&config.start_spawn).is_some());
            if has_start_spawn {
                config.start_spawn.clone()
            } else {
                String::new()
            }
        });
        state.current_room = room;
        let mut game = Self::new(shared, texts, state, StartAt::Spawn(spawn), false);
        if let Some(label) = &start.label {
            // Queued after the room's own `on_load`, which runs first.
            game.vm.queue_main(label, None);
        }
        game
    }

    /// Continues from a save. The room's `on_load` and ambient scripts run
    /// as on any room entry; scripts that were running at save time do not
    /// resume.
    pub fn from_save(shared: Shared, texts: Texts, file: SaveFile) -> Self {
        let version = &shared.config.version;
        if file.game_version != *version {
            log::info!(
                "kayıt oyunun {} sürümüyle yapılmış, şu an {version} / save made with game version {}, now {version}",
                file.game_version,
                file.game_version,
            );
        }
        let state = file.state;
        let start = StartAt::Tile(state.player_tile, state.facing);
        Self::new(shared, texts, state, start, true)
    }

    fn new(
        shared: Shared,
        texts: Texts,
        mut state: GameState,
        start: StartAt,
        loaded: bool,
    ) -> Self {
        // The language is a player setting, not part of the save.
        state.lang = texts.locale.clone();
        let game_dir = &shared.game_dir;
        let config = &shared.config;
        let mut vm = Vm::new(load_scripts(game_dir), config.emotions.clone());
        vm.set_translations(texts.script_table());
        vm.set_currency(config.currency.iter().map(|c| (c.id.clone(), c.value)));
        set_pipes(&mut vm, &texts, config);
        let explore = Explore::new(game_dir, config, &mut state, start, texts.asset_locales());
        let mut dialogue = DialogueBox::new(game_dir, shared.painter.clone(), config.text_speed);
        dialogue.set_locales(texts.asset_locales());
        let mut novel = NovelScene::new(game_dir);
        novel.set_locales(texts.asset_locales());
        let mut audio = Audio::new(game_dir, config, texts.asset_locales());
        if loaded {
            if let Some(id) = &state.music {
                audio.play_music(id);
            }
        }
        let shared_painter = shared.painter.clone();
        let mut game = Self {
            shared,
            texts,
            state,
            menu: None,
            vm,
            explore,
            dialogue,
            novel,
            game_over: None,
            battle: None,
            audio,
            keep_saved_music: loaded,
            fade: ScreenFade::default(),
            input_locked: false,
            show_debug: false,
            console: Console::new(&shared_painter),
        };
        // The start room's RoomEntered event (on_load, ambient) is waiting.
        let events = game
            .explore
            .update(&InputState::default(), 0.0, false, &mut game.state);
        game.handle_world(events);
        game.keep_saved_music = false;
        game
    }

    /// The active language.
    pub fn lang(&self) -> &str {
        &self.texts.locale
    }

    /// Switches the language now: texts, script lines and localized images.
    /// A line already on screen stays in the old language.
    fn set_lang(&mut self, locale: &str) {
        self.texts = self.shared.switch_lang(locale);
        self.state.lang = locale.to_string();
        self.vm.set_translations(self.texts.script_table());
        set_pipes(&mut self.vm, &self.texts, &self.shared.config);
        self.explore.set_locales(self.texts.asset_locales());
        self.dialogue.set_locales(self.texts.asset_locales());
        self.novel.set_locales(self.texts.asset_locales());
        self.audio.set_locales(self.texts.asset_locales());
    }

    // ---- Audio ----

    /// Plays `id` (or stops with `None`) and remembers it in the state, so
    /// saves keep the music.
    fn set_music(&mut self, id: Option<&str>, fade: f32) {
        match id {
            Some(id) => self.audio.play_music(id),
            None => self.audio.stop_music(fade),
        }
        self.state.music = id.map(String::from);
    }

    /// F5: reload scripts, room and images. Running scripts are stopped.
    fn reload(&mut self) {
        log::info!("yeniden yükleniyor / reloading");
        self.vm.set_program(load_scripts(&self.shared.game_dir));
        self.audio.clear_cache();
        self.explore.reload(&mut self.state);
        self.dialogue.close();
        self.novel.end();
        self.novel.clear_cache();
        self.fade = ScreenFade::default();
        self.input_locked = false;
        for (label, object) in self.explore.room_ambient() {
            self.vm.start_ambient(&label, object);
        }
    }

    /// One frame. Returns `Some` when the game should be left.
    pub fn update(&mut self, input: &InputState, dt: f32) -> Option<GameExit> {
        // While the console is open the game runs on, but sees no keys.
        let idle = InputState::default();
        let input = if self.update_console(input, dt) {
            &idle
        } else {
            input
        };
        self.state.play_time += f64::from(dt);
        self.audio.update(dt);
        if self.shared.dev_tools && input.pressed(Action::DebugOverlay) {
            self.show_debug = !self.show_debug;
        }

        if let Some(screen) = &mut self.game_over {
            let config = &self.shared.config;
            return match screen.update(
                input,
                dt,
                &self.shared.store,
                config.save_slots,
                &self.texts,
            ) {
                GameOverAction::None => None,
                GameOverAction::Load(file) => Some(GameExit::Load(file)),
                GameOverAction::ToTitle => Some(GameExit::ToTitle),
            };
        }
        if let Some(b) = &mut self.battle {
            let outcome = b.scene.update(input, dt);
            for id in b.scene.take_sounds() {
                self.audio.sfx(&id);
            }
            if let Some(outcome) = outcome {
                self.finish_battle(outcome);
            }
            return None;
        }
        if self.menu.is_some() {
            return self.update_menu(input);
        }

        if self.shared.dev_tools && input.pressed(Action::Reload) {
            self.reload();
        }

        if let Some((thread, reply)) = self.dialogue.update(input, dt) {
            self.vm.reply(thread, reply);
        }

        let control = !self.vm.main_busy()
            && !self.input_locked
            && !self.dialogue.is_active()
            && self.fade.anim.is_none();
        if control && input.pressed(Action::CycleLeader) && self.shared.config.allow_leader_switch {
            self.state.party.rotate_left(1);
        }
        let events = self.explore.update(input, dt, control, &mut self.state);
        self.explore.write_position(&mut self.state);
        self.handle_world(events);

        self.update_fade(dt);

        let requests = self.vm.update(&mut self.state, dt);
        for r in requests {
            self.handle_command(r.thread, r.command);
            if self.game_over.is_some() {
                // Anything after it this frame belongs to a finished game.
                return None;
            }
        }
        self.dialogue.end_frame();

        // Opened last, so the key press that opens it is not seen by it.
        if control && self.menu.is_none() && input.pressed(Action::Menu) && self.explore.is_idle() {
            self.menu = Some(MenuStack::main(self.shared.painter.clone()));
        }
        None
    }

    // ---- Debug console ----

    /// Opens, closes and runs the console. Returns whether it is open.
    fn update_console(&mut self, input: &InputState, dt: f32) -> bool {
        if !self.shared.dev_tools {
            return false;
        }
        if !self.console.is_open() {
            if input.pressed(Action::Console) {
                self.console.open();
                return true;
            }
            return false;
        }
        if let ConsoleEvent::Run(line) = self.console.update(dt) {
            match line.as_str() {
                "help" | "?" => {
                    for l in HELP {
                        self.console.print(*l, GRAY);
                    }
                }
                "clear" => self.console.clear_output(),
                _ => match (self.vm.main_busy(), self.vm.run_line(&line)) {
                    (true, Ok(())) => self.console.print(
                        "başka bir script bitince çalışacak / queued after the running script",
                        GRAY,
                    ),
                    (false, Ok(())) => {}
                    (_, Err(e)) => self
                        .console
                        .print_error(format!("{}: {}", e.col, e.message)),
                },
            }
        }
        self.console.is_open()
    }

    pub fn draw_console(&self) {
        self.console.draw();
    }

    // ---- Menu and saving ----

    /// Whether saving is possible now: `Err` holds the `ui_text` key that
    /// says why not. At a save point only `save_mode disabled` stops it;
    /// from the menu the room must also allow it.
    fn can_save(&self, at_save_point: bool) -> Result<(), &'static str> {
        match self.state.save_policy {
            SavePolicy::Disabled => Err("save_disabled"),
            _ if at_save_point => Ok(()),
            SavePolicy::PointsOnly => Err("save_points_only"),
            SavePolicy::Anywhere if !self.explore.room_save_allowed() => Err("save_not_here"),
            SavePolicy::Anywhere => Ok(()),
        }
    }

    fn open_save_point(&mut self, thread: Option<ThreadId>) {
        let ctx = MenuCtx {
            state: &self.state,
            config: &self.shared.config,
            store: &self.shared.store,
            texts: &self.texts,
            languages: &self.shared.languages,
            can_save: self.can_save(true),
        };
        self.menu = Some(MenuStack::save_point(
            self.shared.painter.clone(),
            thread,
            &ctx,
        ));
    }

    fn update_menu(&mut self, input: &InputState) -> Option<GameExit> {
        // Taken out so the menu and the rest of `self` can be used together.
        let mut menu = self.menu.take()?;
        let at_save_point = menu.is_save_point();
        let ctx = MenuCtx {
            state: &self.state,
            config: &self.shared.config,
            store: &self.shared.store,
            texts: &self.texts,
            languages: &self.shared.languages,
            can_save: self.can_save(at_save_point),
        };
        match menu.update(input, &ctx) {
            MenuAction::None => {}
            MenuAction::Save(slot) => {
                let result = self.write_save(slot).map_err(|e| e.to_string());
                let ctx = MenuCtx {
                    state: &self.state,
                    config: &self.shared.config,
                    store: &self.shared.store,
                    texts: &self.texts,
                    languages: &self.shared.languages,
                    can_save: self.can_save(at_save_point),
                };
                menu.saved(result, &ctx);
            }
            MenuAction::Load(file) => return Some(GameExit::Load(file)),
            MenuAction::ToTitle => return Some(GameExit::ToTitle),
            MenuAction::SetLang(locale) => self.set_lang(&locale),
            MenuAction::Closed => {
                if let Some(thread) = menu.thread {
                    self.vm.reply(thread, Reply::Done);
                }
                return None;
            }
        }
        self.menu = Some(menu);
        None
    }

    fn write_save(&mut self, slot: Slot) -> Result<(), data::SaveError> {
        self.explore.write_position(&mut self.state);
        let file = SaveFile::new(&self.shared.config.version, self.state.clone());
        let result = self.shared.store.write(slot, &file);
        match &result {
            Ok(()) => log::info!(
                "kaydedildi / saved: {}",
                self.shared.store.path(slot).display()
            ),
            Err(e) => log::error!("{e}"),
        }
        result
    }

    fn handle_world(&mut self, events: Vec<WorldEvent>) {
        for e in events {
            match e {
                WorldEvent::RunMain { label, object } => self.vm.queue_main(&label, object),
                WorldEvent::RoomEntered {
                    room,
                    on_load,
                    music,
                    ambient,
                } => {
                    if !self.keep_saved_music {
                        match music.as_deref() {
                            Some("none") => self.set_music(None, 0.0),
                            Some(id) => self.set_music(Some(id), 0.0),
                            None => {}
                        }
                    }
                    self.vm.stop_all_ambient();
                    for (label, object) in ambient {
                        self.vm.start_ambient(&label, object);
                    }
                    if let Some(label) = on_load {
                        self.vm.queue_main(&label, None);
                    }
                    // After the room's own `on_load`.
                    self.vm.run_hooks("room_enter", Some(&room));
                }
                WorldEvent::MoveDone(thread) => self.vm.reply(thread, Reply::Done),
                WorldEvent::SavePoint => self.open_save_point(None),
            }
        }
    }

    fn handle_command(&mut self, thread: ThreadId, command: Command) {
        match command {
            Command::Say { speaker, text, .. } => {
                let name = match speaker.as_str() {
                    "narrator" | "sign" => None,
                    id => Some(self.texts.character(id)),
                };
                self.dialogue.say(thread, &speaker, name, &text);
            }
            Command::Menu(choices) => {
                self.dialogue
                    .menu(thread, choices.into_iter().map(|c| c.text).collect());
            }
            Command::Show { who, kind, emotion } => {
                let emotion = if emotion.is_empty() {
                    self.state
                        .members
                        .get(&who)
                        .map_or("neutral".to_string(), |m| m.emotion.clone())
                } else {
                    emotion
                };
                // The VM resolves `Auto` (portrait outside `novel:`, full
                // body inside); `Auto` here would be a VM bug, treat it
                // as a portrait.
                if kind == ShowKind::Fullbody {
                    self.novel.show(&who, &emotion);
                } else {
                    self.dialogue.show_portrait(&who, &emotion);
                }
            }
            Command::Hide(who) => {
                self.dialogue.hide_portrait(&who);
                self.novel.hide(&who);
            }
            Command::NovelBegin => self.novel.begin(),
            Command::NovelEnd => self.novel.end(),
            Command::Bg(name) => self.novel.set_bg(&name),
            Command::GameOver => self.start_game_over(),
            Command::Battle { encounter, music } => {
                self.start_battle(thread, &encounter, music.as_deref())
            }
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
            Command::Music(id) => self.set_music(Some(&id), 0.0),
            Command::StopMusic(secs) => self.set_music(None, secs),
            Command::Sfx(id) => self.audio.sfx(&id),
            Command::SaveMenu => self.open_save_point(Some(thread)),
            Command::Autosave => match self.state.save_policy {
                SavePolicy::Disabled => log::warn!(
                    "autosave: kayıt kapalı (save_mode disabled), atlandı / saving is disabled, skipped"
                ),
                _ => {
                    // Errors are logged inside; an autosave never stops the game.
                    let _ = self.write_save(Slot::Auto);
                }
            },
            Command::MainFinished => {
                self.dialogue.close();
                self.novel.script_finished();
            }
        }
    }

    // ---- Battle ----

    fn start_battle(&mut self, thread: ThreadId, encounter: &str, music: Option<&str>) {
        let Some((scene, enc_music)) = BattleScene::start(
            &self.shared.game_dir,
            &self.shared.config,
            &self.state,
            &self.texts,
            self.shared.painter.clone(),
            encounter,
        ) else {
            self.vm.reply(thread, Reply::Battle(BattleOutcome::Win));
            return;
        };
        log::info!("battle {encounter}");
        let music_before = self.state.music.clone();
        // `battle ... music <id>` wins over the encounter's music.
        if let Some(id) = music.or((!enc_music.is_empty()).then_some(enc_music.as_str())) {
            self.set_music(Some(id), 0.0);
        }
        self.dialogue.close();
        self.battle = Some(ActiveBattle {
            scene,
            thread,
            music_before,
        });
    }

    /// Writes HP back, hands out EXP and money on a win, brings the music
    /// back and lets the waiting script go on.
    fn finish_battle(&mut self, outcome: BattleOutcome) {
        let Some(b) = self.battle.take() else {
            return;
        };
        let mut fighters = Vec::new();
        for f in b.scene.results() {
            self.state.member_mut(&f.id).hp = f.hp;
            fighters.push((f.id.clone(), f.damage_taken));
        }
        if outcome == BattleOutcome::Win {
            let (exp, money) = b.scene.rewards();
            self.state.wallet = self.state.wallet.saturating_add(money);
            let got =
                self.state
                    .give_battle_exp(exp, &fighters, self.shared.config.exp_damage_weight);
            log::info!("battle won: +{money} money, exp {got:?}");
        } else {
            log::info!("battle lost");
        }
        if self.state.music != b.music_before {
            self.set_music(b.music_before.as_deref(), 0.5);
        }
        self.vm.reply(b.thread, Reply::Battle(outcome));
    }

    /// Shows the default game over screen. The VM has already stopped the
    /// main script and dropped queued ones.
    fn start_game_over(&mut self) {
        log::info!("game over");
        if !self.shared.config.game_over_sfx.is_empty() {
            self.audio.sfx(&self.shared.config.game_over_sfx);
        }
        self.vm.stop_all_ambient();
        self.dialogue.close();
        self.novel.end();
        self.set_music(None, 1.0);
        self.fade = ScreenFade::default();
        self.input_locked = false;
        self.menu = None;
        self.game_over = Some(GameOverScreen::new(
            self.shared.painter.clone(),
            &self.shared.store,
            self.shared.config.save_slots,
        ));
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
        if let Some(screen) = &self.game_over {
            screen.draw(&self.texts);
            return;
        }
        if let Some(b) = &mut self.battle {
            b.scene.draw(&self.texts, &self.shared.config);
            return;
        }
        // A novel scene covers the world completely.
        if !self.novel.is_active() {
            self.explore.draw(self.show_debug);
        }
        self.novel.draw();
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
        if let Some(menu) = &self.menu {
            let ctx = MenuCtx {
                state: &self.state,
                config: &self.shared.config,
                store: &self.shared.store,
                texts: &self.texts,
                languages: &self.shared.languages,
                can_save: self.can_save(menu.is_save_point()),
            };
            menu.draw(&ctx);
        }
    }

    /// Lines for the F1 overlay.
    pub fn debug_lines(&self) -> Vec<String> {
        let mut lines = self.explore.debug_lines();
        lines.push(format!(
            "money {}  items {:?}",
            self.state.wallet, self.state.inventory
        ));
        lines.push(format!(
            "lang {}  music {}  save {:?}{}  time {:.0}s",
            self.texts.locale,
            self.audio.current_music().unwrap_or("-"),
            self.state.save_policy,
            if self.explore.room_save_allowed() {
                ""
            } else {
                " (room: no)"
            },
            self.state.play_time
        ));
        if let Some(b) = &self.battle {
            lines.push(format!("battle {:?}", b.scene.phase()));
        }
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

/// Text pipes for `{var:x|pipe}` in scripts. Registered again when the
/// language changes, so names follow it.
fn set_pipes(vm: &mut Vm, texts: &Texts, config: &data::GameConfig) {
    let money = texts.money_formatter(config);
    vm.set_pipe(
        "money",
        Box::new(move |v| match v {
            // Negative amounts show as 0: a wallet cannot go below it.
            data::Value::Int(n) => Some(money((*n).max(0) as u64)),
            data::Value::Float(f) => Some(money(f.max(0.0).round() as u64)),
            _ => None,
        }),
    );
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
            match data::vfs::read_to_string(&p) {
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
    for path in data::vfs::list(dir) {
        if data::vfs::is_dir(&path) {
            collect_story_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "story") {
            out.push(path);
        }
    }
}
