//! `Explore` mode: walking around a room on the grid.

pub mod camera;
pub mod movement;

use std::path::{Path, PathBuf};

use data::room::{DoorTarget, TileLayer};
use data::{Dir, GameConfig, ObjectKind, Room};
use macroquad::prelude::*;

use crate::assets::{draw_missing, TextureCache};
use crate::input::{Action, InputState};
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use camera::camera_origin;
use movement::{update_player, DirInput, Mover, StepTiming};

/// Length of the fade out and of the fade in when going through a door.
const FADE_TIME: f32 = 0.15;
/// Size, in tiles, of the empty room shown when a room fails to load.
const FALLBACK_ROOM_SIZE: (u32, u32) = (20, 15);

enum Transition {
    FadeOut { t: f32, target: DoorTarget },
    FadeIn { t: f32 },
}

pub struct Explore {
    game_dir: PathBuf,
    timing: StepTiming,
    expected_tile_size: u32,
    room: Room,
    /// One entry per `room.tilesets`; `None` = image missing.
    tileset_textures: Vec<Option<Texture2D>>,
    textures: TextureCache,
    player: Mover,
    transition: Option<Transition>,
}

impl Explore {
    pub fn new(game_dir: &Path, config: &GameConfig) -> Self {
        let room = load_room(game_dir, &config.start_room, config.tile_size).unwrap_or_else(|| {
            Room::empty(
                &config.start_room,
                FALLBACK_ROOM_SIZE.0,
                FALLBACK_ROOM_SIZE.1,
                config.tile_size,
            )
        });
        let mut explore = Self {
            game_dir: game_dir.to_path_buf(),
            timing: StepTiming {
                walk: config.walk_step_time,
                run: config.run_step_time,
                tap_threshold: config.tap_threshold,
            },
            expected_tile_size: config.tile_size,
            room: Room::empty("", 1, 1, config.tile_size),
            tileset_textures: Vec::new(),
            textures: TextureCache::default(),
            player: Mover::new((0, 0), Dir::Down),
            transition: None,
        };
        explore.enter_room(room, &config.start_spawn);
        explore
    }

    /// Switches to `room` and places the player on `spawn`.
    fn enter_room(&mut self, room: Room, spawn: &str) {
        let (tile, facing) = room.spawn(spawn).unwrap_or_else(|| {
            log::warn!(
                "oda '{}': spawn '{spawn}' bulunamadı, (0,0) kullanılıyor / spawn not found, using (0,0)",
                room.id
            );
            ((0, 0), Dir::Down)
        });
        self.player.teleport(tile, facing);
        self.set_room(room);
    }

    fn set_room(&mut self, room: Room) {
        self.tileset_textures = room
            .tilesets
            .iter()
            .map(|ts| self.textures.get(&ts.image))
            .collect();
        self.room = room;
        log::info!("oda / room: {}", self.room.id);
    }

    /// F5: reload the current room and its images from disk, keeping the
    /// player where they stand.
    pub fn reload(&mut self) {
        self.textures.clear();
        if let Some(room) = load_room(&self.game_dir, &self.room.id, self.expected_tile_size) {
            self.set_room(room);
        } else {
            // Keep playing the old room; textures are reloaded below.
            let room = std::mem::replace(&mut self.room, Room::empty("", 1, 1, 32));
            self.set_room(room);
        }
    }

    pub fn update(&mut self, input: &InputState, dt: f32) {
        if input.pressed(Action::Reload) {
            self.reload();
        }

        match &mut self.transition {
            Some(Transition::FadeOut { t, target }) => {
                *t += dt;
                if *t >= FADE_TIME {
                    let target = target.clone();
                    self.go_through_door(&target);
                    self.transition = Some(Transition::FadeIn { t: 0.0 });
                }
                return;
            }
            Some(Transition::FadeIn { t }) => {
                *t += dt;
                if *t >= FADE_TIME {
                    self.transition = None;
                }
                return;
            }
            None => {}
        }

        let room = &self.room;
        let blocked = |x, y| room.is_blocked(x, y);
        let arrived = update_player(
            &mut self.player,
            dir_input(input),
            &self.timing,
            dt,
            &blocked,
        );

        if let Some((x, y)) = arrived {
            let door = self.room.objects_at(x, y).find_map(|o| o.door_target());
            if let Some(target) = door {
                self.transition = Some(Transition::FadeOut { t: 0.0, target });
            }
        }
    }

    fn go_through_door(&mut self, target: &DoorTarget) {
        match load_room(&self.game_dir, &target.room, self.expected_tile_size) {
            Some(room) => self.enter_room(room, &target.spawn),
            None => log::warn!(
                "kapı hedefi '{}' yüklenemedi, odada kalınıyor / door target could not be loaded, staying",
                target.room
            ),
        }
    }

    /// Draws into the virtual screen.
    pub fn draw(&self, debug: bool) {
        let ts = self.room.tile_size as f32;
        let (px, py) = self.player.position();
        let (rw, rh) = self.room.pixel_size();
        let origin = camera_origin(
            (px * ts + ts / 2.0, py * ts + ts / 2.0),
            (rw as f32, rh as f32),
            (VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32),
        );

        for layer in &self.room.layers_below {
            self.draw_layer(layer, origin);
        }
        self.draw_player(origin);
        for layer in &self.room.layers_above {
            self.draw_layer(layer, origin);
        }
        if debug {
            self.draw_debug_world(origin);
        }
        self.draw_fade();
    }

    /// Lines for the F1 overlay.
    pub fn debug_lines(&self) -> Vec<String> {
        let (fx, fy) = self.player.facing_tile();
        let facing_obj = self
            .room
            .objects_at(fx, fy)
            .map(|o| o.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        vec![
            format!("room {}", self.room.id),
            format!(
                "tile {:?} facing {:?} -> {}",
                self.player.tile,
                self.player.facing,
                if facing_obj.is_empty() {
                    "-"
                } else {
                    &facing_obj
                }
            ),
        ]
    }

    /// Draws only the tiles that are on screen.
    fn draw_layer(&self, layer: &TileLayer, origin: (f32, f32)) {
        let ts = self.room.tile_size as f32;
        let (x0, x1) = visible_range(origin.0, ts, VIRTUAL_WIDTH as f32, self.room.width);
        let (y0, y1) = visible_range(origin.1, ts, VIRTUAL_HEIGHT as f32, self.room.height);

        for ty in y0..y1 {
            for tx in x0..x1 {
                let gid = layer.tiles[(ty * self.room.width + tx) as usize];
                if gid == 0 {
                    continue;
                }
                let x = tx as f32 * ts - origin.0;
                let y = ty as f32 * ts - origin.1;
                self.draw_tile(gid, x, y, ts);
            }
        }
    }

    fn draw_tile(&self, gid: u32, x: f32, y: f32, ts: f32) {
        // The tileset that owns a gid is the one with the largest first_gid <= gid.
        let owner = self
            .room
            .tilesets
            .iter()
            .enumerate()
            .filter(|(_, t)| t.first_gid <= gid)
            .max_by_key(|(_, t)| t.first_gid);
        let Some((i, tileset)) = owner else {
            return draw_missing(x, y, ts, ts);
        };
        match (&self.tileset_textures[i], tileset.source_rect(gid)) {
            (Some(tex), Some((sx, sy, sw, sh))) => draw_texture_ex(
                tex,
                x,
                // Taller tiles grow upwards from the bottom of their cell, as in Tiled.
                y + ts - sh as f32,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(sx as f32, sy as f32, sw as f32, sh as f32)),
                    ..Default::default()
                },
            ),
            _ => draw_missing(x, y, ts, ts),
        }
    }

    /// Placeholder until sprites arrive in M2: a box with a mark on the facing side.
    fn draw_player(&self, origin: (f32, f32)) {
        let ts = self.room.tile_size as f32;
        let (px, py) = self.player.position();
        let x = (px * ts - origin.0).round();
        let y = (py * ts - origin.1).round();
        let pad = ts / 8.0;
        draw_rectangle(x + pad, y + pad, ts - 2.0 * pad, ts - 2.0 * pad, WHITE);

        let mark = ts / 4.0;
        let (mx, my) = match self.player.facing {
            Dir::Up => (x + (ts - mark) / 2.0, y + pad),
            Dir::Down => (x + (ts - mark) / 2.0, y + ts - pad - mark),
            Dir::Left => (x + pad, y + (ts - mark) / 2.0),
            Dir::Right => (x + ts - pad - mark, y + (ts - mark) / 2.0),
        };
        draw_rectangle(mx, my, mark, mark, DARKBLUE);
    }

    fn draw_debug_world(&self, origin: (f32, f32)) {
        let ts = self.room.tile_size as f32;
        let w = self.room.width;
        for (i, &blocked) in self.room.collision.iter().enumerate() {
            if blocked {
                let (tx, ty) = (i as u32 % w, i as u32 / w);
                draw_rectangle(
                    tx as f32 * ts - origin.0,
                    ty as f32 * ts - origin.1,
                    ts,
                    ts,
                    Color::new(1.0, 0.0, 0.0, 0.3),
                );
            }
        }
        for o in &self.room.objects {
            let color = match o.kind {
                ObjectKind::Door => YELLOW,
                ObjectKind::Spawn => SKYBLUE,
                _ if o.is_solid() => ORANGE,
                _ => LIGHTGRAY,
            };
            let x = o.rect.x as f32 * ts - origin.0;
            let y = o.rect.y as f32 * ts - origin.1;
            draw_rectangle_lines(x, y, o.rect.w as f32 * ts, o.rect.h as f32 * ts, 2.0, color);
            draw_text(&o.id, x + 2.0, y + 10.0, 12.0, color);
        }
    }

    fn draw_fade(&self) {
        let alpha = match &self.transition {
            Some(Transition::FadeOut { t, .. }) => t / FADE_TIME,
            Some(Transition::FadeIn { t }) => 1.0 - t / FADE_TIME,
            None => return,
        };
        draw_rectangle(
            0.0,
            0.0,
            VIRTUAL_WIDTH as f32,
            VIRTUAL_HEIGHT as f32,
            Color::new(0.0, 0.0, 0.0, alpha.clamp(0.0, 1.0)),
        );
    }
}

/// Loads a room, logging instead of failing.
fn load_room(game_dir: &Path, id: &str, expected_tile_size: u32) -> Option<Room> {
    match data::tiled::load_room(game_dir, id) {
        Ok(room) => {
            if room.tile_size != expected_tile_size {
                log::warn!(
                    "oda '{id}': kare boyutu {} ama game.ron {expected_tile_size} diyor / \
                     tile size differs from game.ron",
                    room.tile_size
                );
            }
            Some(room)
        }
        Err(e) => {
            log::error!("{e}");
            None
        }
    }
}

/// Tile index range `[start, end)` visible on one axis.
fn visible_range(origin: f32, tile: f32, view: f32, count: u32) -> (u32, u32) {
    let start = (origin / tile).floor().max(0.0) as u32;
    let end = ((origin + view) / tile).ceil().max(0.0) as u32;
    (start.min(count), end.min(count))
}

/// Picks the most recently pressed held direction (shortest hold time).
fn dir_input(input: &InputState) -> DirInput {
    const DIRS: [(Action, Dir); 4] = [
        (Action::Up, Dir::Up),
        (Action::Down, Dir::Down),
        (Action::Left, Dir::Left),
        (Action::Right, Dir::Right),
    ];
    let newest = DIRS
        .iter()
        .filter(|(a, _)| input.held(*a))
        .min_by(|(a, _), (b, _)| input.held_for(*a).total_cmp(&input.held_for(*b)));
    DirInput {
        dir: newest.map(|(_, d)| *d),
        held_for: newest.map_or(0.0, |(a, _)| input.held_for(*a)),
        run: input.held(Action::Run),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_range_clamps() {
        assert_eq!(visible_range(0.0, 32.0, 640.0, 100), (0, 20));
        assert_eq!(visible_range(16.0, 32.0, 640.0, 100), (0, 21));
        assert_eq!(visible_range(-128.0, 32.0, 640.0, 12), (0, 12));
    }

    #[test]
    fn newest_direction_wins() {
        let mut input = InputState::default();
        input.update(0.1, |a| a == Action::Right);
        input.update(0.1, |a| a == Action::Right || a == Action::Up);
        let d = dir_input(&input);
        assert_eq!(d.dir, Some(Dir::Up));
        assert_eq!(d.held_for, 0.0);
    }
}
