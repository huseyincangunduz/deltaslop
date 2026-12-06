//! `runner <game_dir>`: opens a game folder and runs it.

use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use data::GameConfig;

const USAGE: &str = "kullanım / usage: runner <oyun_klasörü / game_dir>";

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let game_dir = parse_args()?;
    if !game_dir.is_dir() {
        bail!(
            "{}: oyun klasörü bulunamadı / game folder not found\n{USAGE}",
            game_dir.display()
        );
    }

    let config = GameConfig::load(&game_dir).context("game.ron yüklenemedi / failed to load")?;

    // macroquad normally uses the `#[macroquad::main]` attribute, which fixes
    // the window settings at compile time. We need the title from game.ron,
    // so we start the window by hand with settings computed at runtime.
    let conf = engine::window_conf(&config);
    macroquad::Window::from_config(conf, engine::run(game_dir, config));
    Ok(())
}

fn parse_args() -> Result<PathBuf> {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next() else {
        bail!("{USAGE}");
    };
    if let Some(extra) = args.next() {
        bail!("beklenmeyen argüman / unexpected argument: {extra}\n{USAGE}");
    }
    Ok(PathBuf::from(dir))
}
