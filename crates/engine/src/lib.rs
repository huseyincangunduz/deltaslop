//! Engine runtime: window, virtual screen, input, modes and the game loop.

pub mod assets;
pub mod dialogue;
pub mod game;
pub mod input;
pub mod screen;
pub mod sprites;
pub mod text;
pub mod world;

use std::path::PathBuf;

use data::GameConfig;
use macroquad::prelude::*;

use game::Game;
use input::{Action, InputState, KeyBindings};
use screen::{VirtualScreen, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};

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

/// Main loop. Runs until the window is closed.
pub async fn run(game_dir: PathBuf, config: GameConfig) {
    log::info!("starting \"{}\"", config.title);

    let screen = VirtualScreen::new();
    let bindings = KeyBindings::default();
    let mut input = InputState::default();
    let mut game = Game::new(&game_dir, config);

    loop {
        // Clamp so a long stall (window drag, breakpoint) doesn't teleport anything.
        let dt = get_frame_time().min(0.1);
        input.update(dt, |a| bindings.is_down(a));
        game.update(&input, dt);

        screen.begin();
        clear_background(BLACK);
        game.draw();
        if game.show_debug {
            draw_debug_text(&input, &game);
        }
        screen.present();

        next_frame().await;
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
