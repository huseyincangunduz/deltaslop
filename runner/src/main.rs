//! `runner`: opens a game and runs it.
//!
//! ```text
//! runner [<game_dir> | <game.pak>] [--start-room <room>[/<spawn>]] [--start-label <label>] [--debug]
//! ```
//! - A folder with `game.ron` runs from its raw files (development: F1
//!   overlay, F5 reload and the `~` console are on).
//! - A `.pak` file, or a folder holding `game.pak`, runs packed
//!   (distribution: debug tools off unless `--debug`).
//! - Without a path, `game.pak` next to the executable is used.
//! - `--start-room` / `--start-label` skip the title and start a new game
//!   in that room and/or run that label (DESIGN.md §10).

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use data::vfs::{self, Pak};
use data::GameConfig;
use engine::{DevStart, RunOptions};

const USAGE: &str = "kullanım / usage: runner [<oyun_klasörü / game_dir> | <game.pak>] \
                     [--start-room <oda / room>[/<spawn>]] [--start-label <label>] [--debug]";

const PAK_NAME: &str = "game.pak";

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args = parse_args(std::env::args().skip(1))?;
    let (game_dir, packed) = open_game(args.path)?;
    let config = GameConfig::load(&game_dir).context("game.ron yüklenemedi / failed to load")?;

    let start = (args.start_room.is_some() || args.start_label.is_some()).then(|| {
        let (room, spawn) = match args.start_room {
            Some(r) => match r.split_once('/') {
                Some((room, spawn)) => (Some(room.to_string()), Some(spawn.to_string())),
                None => (Some(r), None),
            },
            None => (None, None),
        };
        DevStart {
            room,
            spawn,
            label: args.start_label,
        }
    });
    let options = RunOptions {
        start,
        dev_tools: !packed || args.debug,
    };

    // macroquad normally uses the `#[macroquad::main]` attribute, which fixes
    // the window settings at compile time. We need the title from game.ron,
    // so we start the window by hand with settings computed at runtime.
    let conf = engine::window_conf(&config);
    macroquad::Window::from_config(conf, engine::run(game_dir, config, options));
    Ok(())
}

#[derive(Debug, Default, PartialEq)]
struct Args {
    path: Option<PathBuf>,
    start_room: Option<String>,
    start_label: Option<String>,
    debug: bool,
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<Args> {
    let mut out = Args::default();
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .with_context(|| format!("{name} bir değer bekliyor / needs a value\n{USAGE}"))
        };
        match arg.as_str() {
            "--start-room" => out.start_room = Some(value("--start-room")?),
            "--start-label" => out.start_label = Some(value("--start-label")?),
            "--debug" => out.debug = true,
            "-h" | "--help" => bail!("{USAGE}"),
            flag if flag.starts_with("--") => {
                bail!("bilinmeyen seçenek / unknown option: {flag}\n{USAGE}")
            }
            _ if out.path.is_none() => out.path = Some(PathBuf::from(arg)),
            _ => bail!("beklenmeyen argüman / unexpected argument: {arg}\n{USAGE}"),
        }
    }
    Ok(out)
}

/// Finds the game and mounts its pak if it has one. Returns the game root
/// and whether it runs packed.
fn open_game(path: Option<PathBuf>) -> Result<(PathBuf, bool)> {
    let path = match path {
        Some(p) => p,
        None => {
            let exe = std::env::current_exe().context("exe yolu / exe path")?;
            let beside = exe.with_file_name(PAK_NAME);
            if !beside.is_file() {
                bail!("{USAGE}\n({} bulunamadı / not found)", beside.display());
            }
            beside
        }
    };
    if path.is_dir() {
        if path.join("game.ron").is_file() {
            return Ok((path, false));
        }
        if path.join(PAK_NAME).is_file() {
            return mount(&path.join(PAK_NAME));
        }
        bail!(
            "{}: oyun klasörü değil (game.ron veya {PAK_NAME} yok) / not a game folder\n{USAGE}",
            path.display()
        );
    }
    if path.is_file() {
        return mount(&path);
    }
    bail!("{}: bulunamadı / not found\n{USAGE}", path.display());
}

/// Mounts a pak; the game root is the folder the pak is in, so saves and
/// logs name a real place.
fn mount(pak_path: &Path) -> Result<(PathBuf, bool)> {
    let pak = Pak::load(pak_path)?;
    let root = pak_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    log::info!(
        "{}: {} dosya paketten okunuyor / files read from the pak",
        pak_path.display(),
        pak.files.len()
    );
    vfs::mount(root.clone(), pak);
    Ok((root, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<Args> {
        parse_args(s.split_whitespace().map(String::from))
    }

    #[test]
    fn parses_args() {
        assert_eq!(parse("").unwrap(), Args::default());
        let a = parse("games/demo --start-room ev/kapi --start-label test --debug").unwrap();
        assert_eq!(a.path, Some(PathBuf::from("games/demo")));
        assert_eq!(a.start_room.as_deref(), Some("ev/kapi"));
        assert_eq!(a.start_label.as_deref(), Some("test"));
        assert!(a.debug);
        assert!(parse("--start-room").is_err());
        assert!(parse("a b").is_err());
        assert!(parse("--fast").is_err());
    }
}
