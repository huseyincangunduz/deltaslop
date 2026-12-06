//! Engine runtime. M0: window, virtual 640×480 screen, input abstraction.

pub mod input;
pub mod screen;

use data::GameConfig;
use macroquad::prelude::*;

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
pub async fn run(game: GameConfig) {
    log::info!("starting \"{}\"", game.title);

    let screen = VirtualScreen::new();
    let bindings = KeyBindings::default();
    let mut input = InputState::default();
    let mut show_debug = true;

    loop {
        let dt = get_frame_time();
        input.update(dt, |a| bindings.is_down(a));

        if input.pressed(Action::DebugOverlay) {
            show_debug = !show_debug;
        }

        screen.begin();
        clear_background(BLACK);
        if show_debug {
            draw_debug_overlay(&input);
        }
        screen.present();

        next_frame().await;
    }
}

fn draw_debug_overlay(input: &InputState) {
    draw_text(format!("FPS {}", get_fps()), 4.0, 14.0, 16.0, GREEN);

    // List held actions so the input layer can be checked by eye.
    let held: Vec<String> = Action::ALL
        .iter()
        .filter(|&&a| input.held(a))
        .map(|a| format!("{a:?}"))
        .collect();
    if !held.is_empty() {
        draw_text(held.join(" "), 4.0, 30.0, 16.0, GREEN);
    }
}
