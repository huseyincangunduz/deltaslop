//! Engine runtime: window, virtual screen, input, modes and the game loop.

pub mod assets;
pub mod audio;
pub mod battle;
pub mod console;
pub mod dialogue;
pub mod game;
pub mod game_over;
pub mod input;
pub mod lang;
pub mod menu;
pub mod novel;
pub mod screen;
pub mod sprites;
pub mod text;
pub mod title;
pub mod ui;
pub mod world;

use std::path::{Path, PathBuf};

use data::lang::available_locales;
use data::{GameConfig, SaveFile, SaveStore, Settings};
use macroquad::prelude::*;

use game::{Game, GameExit};
use input::{Action, InputState, KeyBindings};
use lang::Texts;
use screen::{VirtualScreen, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use title::{Title, TitleAction};
use ui::Painter;

/// Window settings for a game. The window opens at 2× the virtual size.
pub fn window_conf(game: &GameConfig) -> Conf {
    Conf {
        window_title: game.title.clone(),
        window_width: (VIRTUAL_WIDTH * 2) as i32,
        window_height: (VIRTUAL_HEIGHT * 2) as i32,
        window_resizable: true,
        high_dpi: false,
        ..Default::default()
    }
}

/// Skip the title and start a new game here (`--start-room`,
/// `--start-label`, DESIGN.md §10).
#[derive(Debug, Clone, Default)]
pub struct DevStart {
    /// Room to start in; `None` = `game.ron`'s `start_room`.
    pub room: Option<String>,
    /// Spawn in that room; `None` = `start_spawn` if the room has it,
    /// else the room's first spawn.
    pub spawn: Option<String>,
    /// Label to run once the room is entered.
    pub label: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    pub start: Option<DevStart>,
    /// F1 overlay, F5 reload and the `~` console. On for raw game folders,
    /// off for packed games unless `--debug` is given.
    pub dev_tools: bool,
}

/// What every scene needs. Cheap to clone (the config is small, the font
/// is a shared handle).
#[derive(Clone)]
pub struct Shared {
    pub game_dir: PathBuf,
    pub config: GameConfig,
    pub store: SaveStore,
    pub painter: Painter,
    pub settings_path: PathBuf,
    /// Choosable languages: (locale, its own name), source language first.
    pub languages: Vec<(String, String)>,
    pub dev_tools: bool,
}

impl Shared {
    /// Loads a language's texts.
    pub fn texts(&self, locale: &str) -> Texts {
        Texts::load(&self.game_dir, &self.config, locale)
    }

    /// The player chose a language: remember it and load its texts.
    pub fn switch_lang(&self, locale: &str) -> Texts {
        let settings = Settings {
            lang: Some(locale.to_string()),
        };
        if let Err(e) = settings.save(&self.settings_path) {
            log::warn!("{e}");
        }
        self.texts(locale)
    }
}

/// What the main loop is showing.
// Both boxed: the scenes are large and of different sizes; a `Box` keeps
// `Scene` itself one pointer wide (clippy warns about large variants).
enum Scene {
    Title(Box<Title>),
    Playing(Box<Game>),
}

/// Main loop. Runs until the window is closed or Quit is chosen.
pub async fn run(game_dir: PathBuf, config: GameConfig, options: RunOptions) {
    log::info!("starting \"{}\"", config.title);

    let screen = VirtualScreen::new();
    let bindings = KeyBindings::default();
    let mut input = InputState::default();

    let user_dir = user_dir(&game_dir, &config);
    let store = SaveStore::new(user_dir.join("saves"), cfg!(debug_assertions));
    log::info!("kayıt klasörü / save folder: {}", store.dir().display());
    let settings_path = user_dir.join("settings.ron");
    let languages: Vec<(String, String)> = available_locales(&game_dir, &config)
        .into_iter()
        .map(|l| {
            let name = Texts::language_name(&game_dir, &l);
            (l, name)
        })
        .collect();
    // A saved choice that this game no longer offers falls back to the source.
    let mut lang = Settings::load(&settings_path)
        .lang
        .filter(|l| languages.iter().any(|(x, _)| x == l))
        .unwrap_or_else(|| config.source_lang.clone());
    let shared = Shared {
        painter: Painter::new(
            ui::load_font(&game_dir, &config.font, config.font_smooth),
            config.font_size,
            config.line_height,
        ),
        game_dir,
        config,
        store,
        settings_path,
        languages,
        dev_tools: options.dev_tools,
    };

    let title = |lang: &str, selected: Option<usize>| {
        Scene::Title(Box::new(Title::new(
            shared.painter.clone(),
            &shared.config,
            &shared.store,
            shared.texts(lang),
            shared.languages.clone(),
            selected,
        )))
    };
    let play = |lang: &str, file: Option<SaveFile>| {
        let texts = shared.texts(lang);
        Scene::Playing(Box::new(match file {
            Some(file) => Game::from_save(shared.clone(), texts, file),
            None => Game::new_game(shared.clone(), texts),
        }))
    };
    let mut scene = match &options.start {
        Some(start) => Scene::Playing(Box::new(Game::new_game_at(
            shared.clone(),
            shared.texts(&lang),
            start,
        ))),
        None => title(&lang, None),
    };

    loop {
        // Clamp so a long stall (window drag, breakpoint) doesn't teleport anything.
        let dt = get_frame_time().min(0.1);
        input.update(dt, |a| bindings.is_down(a));

        let next = match &mut scene {
            Scene::Title(t) => match t.update(&input, &shared.store) {
                TitleAction::None => None,
                TitleAction::NewGame => Some(play(&lang, None)),
                TitleAction::Load(file) => Some(play(&lang, Some(*file))),
                TitleAction::SetLang(l) => {
                    shared.switch_lang(&l);
                    lang = l;
                    Some(title(&lang, Some(t.selected())))
                }
                TitleAction::Quit => break,
            },
            Scene::Playing(game) => {
                let exit = game.update(&input, dt);
                lang = game.lang().to_string();
                match exit {
                    None => None,
                    Some(GameExit::Load(file)) => Some(play(&lang, Some(*file))),
                    Some(GameExit::ToTitle) => Some(title(&lang, None)),
                }
            }
        };
        if let Some(next) = next {
            // The new scene first updates next frame, when the key that chose
            // it is no longer "pressed", so it cannot act twice. (Resetting
            // `input` here would do the opposite: a key still held would
            // count as a fresh press.)
            scene = next;
        }

        screen.begin();
        clear_background(BLACK);
        match &mut scene {
            Scene::Title(t) => t.draw(&shared.config),
            Scene::Playing(game) => {
                game.draw();
                if game.show_debug {
                    draw_debug_text(&input, game);
                }
                game.draw_console();
            }
        }
        screen.present();

        next_frame().await;
    }
}

/// `<user data>/deltaslop/<game id>`: saves and settings. The id is
/// `game.ron`'s `id`, or the game folder's name. Without a user data folder
/// (rare), the game folder is used.
fn user_dir(game_dir: &Path, config: &GameConfig) -> PathBuf {
    let id = if config.id.is_empty() {
        let dir = game_dir
            .canonicalize()
            .unwrap_or_else(|_| game_dir.to_path_buf());
        dir.file_name()
            .map_or("game".to_string(), |n| n.to_string_lossy().into_owned())
    } else {
        config.id.clone()
    };
    // Keep the folder name portable.
    let id: String = id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    match directories::BaseDirs::new() {
        Some(dirs) => dirs.data_dir().join("deltaslop").join(id),
        None => {
            log::warn!(
                "kullanıcı veri klasörü bulunamadı, kayıtlar oyun klasörüne yazılacak / \
                 no user data folder, saving into the game folder"
            );
            game_dir.to_path_buf()
        }
    }
}

fn draw_debug_text(input: &InputState, game: &Game) {
    let mut lines = vec![format!("FPS {}", get_fps())];
    lines.extend(game.debug_lines());

    // Held actions, so the input layer can be checked by eye.
    let held: Vec<String> = Action::ALL
        .iter()
        .filter(|&&a| input.held(a))
        .map(|a| format!("{a:?}"))
        .collect();
    if !held.is_empty() {
        lines.push(held.join(" "));
    }

    for (i, line) in lines.iter().enumerate() {
        let y = 14.0 + i as f32 * 16.0;
        // Dark backing so text stays readable over any tile.
        let size = measure_text(line, None, 16, 1.0);
        draw_rectangle(
            2.0,
            y - 12.0,
            size.width + 4.0,
            16.0,
            Color::new(0.0, 0.0, 0.0, 0.6),
        );
        draw_text(line, 4.0, y, 16.0, GREEN);
    }
}
