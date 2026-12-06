//! Engine runtime: window, virtual screen, input, modes and the game loop.

pub mod assets;
pub mod dialogue;
pub mod game;
pub mod input;
pub mod menu;
pub mod screen;
pub mod sprites;
pub mod text;
pub mod title;
pub mod ui;
pub mod world;

use std::path::{Path, PathBuf};

use data::{GameConfig, SaveFile, SaveStore};
use macroquad::prelude::*;

use game::{Game, GameExit};
use input::{Action, InputState, KeyBindings};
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

/// What the main loop is showing.
enum Scene {
    Title(Title),
    // Boxed: `Game` is much larger than `Title`, and clippy warns about
    // enum variants of very different sizes.
    Playing(Box<Game>),
}

/// Main loop. Runs until the window is closed or Quit is chosen.
pub async fn run(game_dir: PathBuf, config: GameConfig) {
    log::info!("starting \"{}\"", config.title);

    let screen = VirtualScreen::new();
    let bindings = KeyBindings::default();
    let mut input = InputState::default();
    let painter = Painter::new(ui::load_font(&game_dir, &config.font));
    let store = SaveStore::new(save_dir(&game_dir, &config), cfg!(debug_assertions));
    log::info!("kayıt klasörü / save folder: {}", store.dir().display());

    let title = |config: &GameConfig| Scene::Title(Title::new(painter.clone(), config, &store));
    let play = |file: Option<SaveFile>| {
        let (c, s, p) = (config.clone(), store.clone(), painter.clone());
        Scene::Playing(Box::new(match file {
            Some(file) => Game::from_save(&game_dir, c, s, p, file),
            None => Game::new_game(&game_dir, c, s, p),
        }))
    };
    let mut scene = title(&config);

    loop {
        // Clamp so a long stall (window drag, breakpoint) doesn't teleport anything.
        let dt = get_frame_time().min(0.1);
        input.update(dt, |a| bindings.is_down(a));

        let next = match &mut scene {
            Scene::Title(t) => match t.update(&input, &store) {
                TitleAction::None => None,
                TitleAction::NewGame => Some(play(None)),
                TitleAction::Load(file) => Some(play(Some(*file))),
                TitleAction::Quit => break,
            },
            Scene::Playing(game) => match game.update(&input, dt) {
                None => None,
                Some(GameExit::Load(file)) => Some(play(Some(*file))),
                Some(GameExit::ToTitle) => Some(title(&config)),
            },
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
            Scene::Title(t) => t.draw(&config),
            Scene::Playing(game) => {
                game.draw();
                if game.show_debug {
                    draw_debug_text(&input, game);
                }
            }
        }
        screen.present();

        next_frame().await;
    }
}

/// `<user data>/deltaslop/<game id>/saves`. The id is `game.ron`'s `id`, or
/// the game folder's name. Without a user data folder (rare), saves go to
/// `<game_dir>/saves`.
fn save_dir(game_dir: &Path, config: &GameConfig) -> PathBuf {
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
        Some(dirs) => dirs.data_dir().join("deltaslop").join(id).join("saves"),
        None => {
            log::warn!(
                "kullanıcı veri klasörü bulunamadı, kayıtlar oyun klasörüne yazılacak / \
                 no user data folder, saving into the game folder"
            );
            game_dir.join("saves")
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
