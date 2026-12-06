//! Engine runtime: window, virtual screen, input, explore mode.

pub mod assets;
pub mod input;
pub mod screen;
pub mod sprites;
pub mod world;

use std::path::PathBuf;

use data::GameConfig;
use macroquad::prelude::*;

use input::{Action, InputState, KeyBindings};
use screen::{VirtualScreen, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use world::Explore;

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
pub async fn run(game_dir: PathBuf, game: GameConfig) {
    log::info!("starting \"{}\"", game.title);

    let screen = VirtualScreen::new();
    let bindings = KeyBindings::default();
    let mut input = InputState::default();
    let mut explore = Explore::new(&game_dir, &game);
    let mut show_debug = false;

    loop {
        // Clamp so a long stall (window drag, breakpoint) doesn't teleport anything.
        let dt = get_frame_time().min(0.1);
        input.update(dt, |a| bindings.is_down(a));

        if input.pressed(Action::DebugOverlay) {
            show_debug = !show_debug;
        }
        explore.update(&input, dt);

        screen.begin();
        clear_background(BLACK);
        explore.draw(show_debug);
        if show_debug {
            draw_debug_text(&input, &explore);
        }
        screen.present();

        next_frame().await;
    }
}

fn draw_debug_text(input: &InputState, explore: &Explore) {
    let mut lines = vec![format!("FPS {}", get_fps())];
    lines.extend(explore.debug_lines());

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
