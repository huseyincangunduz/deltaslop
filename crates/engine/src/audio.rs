//! Music and sound effects (`music`, `sfx`, `stop music`, room `music`).
//!
//! Files: `assets/audio/music/<id>.ogg|.wav` and `assets/audio/sfx/<id>...`,
//! with per-language versions like images (`<id>.en-us.ogg`). A missing or
//! broken file is logged once and stays silent; it never stops the game.
//!
//! The game state decides *what* should play (`GameState::music`); this
//! module only makes it audible.

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use data::lang::localized_candidates;
use data::GameConfig;
use macroquad::audio::{
    load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound,
};

const EXTENSIONS: [&str; 2] = ["ogg", "wav"];

struct Playing {
    id: String,
    sound: Sound,
    /// `(elapsed, total)` while fading out.
    fade: Option<(f32, f32)>,
}

pub struct Audio {
    dir: PathBuf,
    locales: Vec<String>,
    /// `music/<id>` or `sfx/<id>` → sound; `None` remembers a failed load
    /// so it warns only once.
    cache: HashMap<String, Option<Sound>>,
    music: Option<Playing>,
    music_volume: f32,
    sfx_volume: f32,
}

impl Audio {
    pub fn new(game_dir: &Path, config: &GameConfig, locales: Vec<String>) -> Self {
        Self {
            dir: game_dir.join("assets").join("audio"),
            locales,
            cache: HashMap::new(),
            music: None,
            music_volume: config.music_volume.clamp(0.0, 1.0),
            sfx_volume: config.sfx_volume.clamp(0.0, 1.0),
        }
    }

    /// Id of the music playing (a fading-out one counts as stopped).
    pub fn current_music(&self) -> Option<&str> {
        self.music
            .as_ref()
            .filter(|m| m.fade.is_none())
            .map(|m| m.id.as_str())
    }

    /// Loops `id`. Nothing happens if it already plays, so walking between
    /// rooms with the same music does not restart it.
    pub fn play_music(&mut self, id: &str) {
        if self.current_music() == Some(id) {
            return;
        }
        self.stop_now();
        if let Some(sound) = self.load("music", id) {
            play_sound(
                &sound,
                PlaySoundParams {
                    looped: true,
                    volume: self.music_volume,
                },
            );
            self.music = Some(Playing {
                id: id.to_string(),
                sound,
                fade: None,
            });
        }
    }

    /// Stops the music, fading out over `secs` (0 = at once).
    pub fn stop_music(&mut self, secs: f32) {
        match &mut self.music {
            Some(m) if secs > 0.0 => {
                if m.fade.is_none() {
                    m.fade = Some((0.0, secs));
                }
            }
            _ => self.stop_now(),
        }
    }

    pub fn sfx(&mut self, id: &str) {
        if let Some(sound) = self.load("sfx", id) {
            play_sound(
                &sound,
                PlaySoundParams {
                    looped: false,
                    volume: self.sfx_volume,
                },
            );
        }
    }

    /// Advances a fade-out.
    pub fn update(&mut self, dt: f32) {
        let Some(m) = &mut self.music else {
            return;
        };
        let Some((t, secs)) = &mut m.fade else {
            return;
        };
        *t += dt;
        let k = (*t / *secs).min(1.0);
        if k >= 1.0 {
            self.stop_now();
        } else {
            set_sound_volume(&m.sound, self.music_volume * (1.0 - k));
        }
    }

    /// Language changed: voice-over style files may differ per language.
    /// The music playing now keeps playing.
    pub fn set_locales(&mut self, locales: Vec<String>) {
        if self.locales != locales {
            self.locales = locales;
            self.cache.clear();
        }
    }

    /// F5: forget loaded files so edited ones are read again.
    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }

    fn stop_now(&mut self) {
        if let Some(m) = self.music.take() {
            stop_sound(&m.sound);
        }
    }

    fn load(&mut self, kind: &str, id: &str) -> Option<Sound> {
        let key = format!("{kind}/{id}");
        if let Some(s) = self.cache.get(&key) {
            return s.clone();
        }
        let sound = match self.find(kind, id) {
            Some(path) => read_sound(&path),
            None => {
                log::warn!(
                    "{}/{id}.ogg|.wav: ses bulunamadı / sound not found",
                    self.dir.join(kind).display()
                );
                None
            }
        };
        self.cache.insert(key, sound.clone());
        sound
    }

    /// First existing file among the localized names and extensions.
    fn find(&self, kind: &str, id: &str) -> Option<PathBuf> {
        let locales: Vec<&str> = self.locales.iter().map(String::as_str).collect();
        EXTENSIONS.iter().find_map(|ext| {
            let base = self.dir.join(kind).join(format!("{id}.{ext}"));
            localized_candidates(&base, &locales)
                .into_iter()
                .find(|p| data::vfs::is_file(p))
        })
    }
}

fn read_sound(path: &Path) -> Option<Sound> {
    let bytes = data::vfs::read(path)
        .map_err(|e| {
            log::warn!(
                "{}: ses okunamadı / could not read sound: {e}",
                path.display()
            )
        })
        .ok()?;
    block_on(load_sound_from_bytes(&bytes))
        .map_err(|e| {
            log::warn!(
                "{}: ses çözülemedi / could not decode sound: {e:?}",
                path.display()
            )
        })
        .ok()
}

impl Drop for Audio {
    /// Leaving a game (back to the title, loading a save) stops its music.
    fn drop(&mut self) {
        self.stop_now();
    }
}

/// Runs a future that finishes without waiting. macroquad's
/// `load_sound_from_bytes` is `async` only because on the web it waits for
/// the browser; on desktop it is ready on the first poll, so the game loop
/// can stay synchronous. `Waker::noop` is fine here because nothing ever
/// needs to wake this future up again.
fn block_on<F: Future>(future: F) -> F::Output {
    // `pin!` fixes the future in place on the stack, which `poll` requires.
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        // Not expected on desktop; yield instead of spinning hard.
        std::thread::yield_now();
    }
}
