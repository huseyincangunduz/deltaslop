//! `Explore` mode: walking around a room on the grid.

pub mod camera;
pub mod movement;
pub mod party;

use std::path::{Path, PathBuf};

use data::room::{DoorTarget, TileLayer};
use data::{CharacterDef, Dir, GameConfig, ObjectKind, Room};
use macroquad::prelude::*;

use crate::assets::{draw_missing, TextureCache};
use crate::input::{Action, InputState};
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::sprites::{draw_character, SpriteCache};
use camera::camera_origin;
use movement::{DirInput, StepTiming};
use party::{AnimClock, PartyMovers};

/// Length of the fade out and of the fade in when going through a door.
const FADE_TIME: f32 = 0.15;
/// Size, in tiles, of the empty room shown when a room fails to load.
const FALLBACK_ROOM_SIZE: (u32, u32) = (20, 15);

/// A party member as shown on the map. `Explore::members[i]` stands in
/// `Explore::movers.slots[i]`; index 0 is the leader.
struct Member {
    def: CharacterDef,
    outfit: String,
    anim: AnimClock,
}

impl Member {
    fn sprite_name(&self) -> String {
        self.def.sprite_name(&self.outfit)
    }
}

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
    sprites: SpriteCache,
    members: Vec<Member>,
    movers: PartyMovers,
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
            sprites: SpriteCache::new(game_dir),
            members: load_members(game_dir, &config.party),
            movers: PartyMovers::new(1, (0, 0), Dir::Down),
            transition: None,
        };
        explore.movers = PartyMovers::new(explore.members.len(), (0, 0), Dir::Down);
        explore.preload_sprites();
        explore.enter_room(room, &config.start_spawn);
        explore
    }

    /// Loads every member's sprite so drawing never has to.
    fn preload_sprites(&mut self) {
        for m in &self.members {
            self.sprites.get(&m.sprite_name(), &mut self.textures);
        }
    }

    /// Makes the member with `id` the leader (slot 0); the others keep their
    /// order. Unknown ids are ignored with a warning.
    pub fn set_leader(&mut self, id: &str) {
        match self.members.iter().position(|m| m.def.id == id) {
            Some(i) => {
                let m = self.members.remove(i);
                self.members.insert(0, m);
            }
            None => log::warn!("'{id}' partide değil / not in the party"),
        }
    }

    /// Debug (F2): the next member becomes the leader, cycling through everyone.
    fn cycle_leader(&mut self) {
        self.members.rotate_left(1);
        log::info!("lider / leader: {}", self.members[0].def.id);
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
        self.movers.teleport(tile, facing);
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
        self.sprites.clear();
        self.preload_sprites();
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
        if input.pressed(Action::CycleLeader) {
            self.cycle_leader();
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
        let arrived = self
            .movers
            .update(dir_input(input), &self.timing, dt, &blocked);

        for (member, mover) in self.members.iter_mut().zip(&self.movers.slots) {
            // Play the walk cycle faster when the step is shorter (running).
            let speed = mover
                .step_state()
                .map_or(1.0, |(_, duration)| self.timing.walk / duration);
            member.anim.update(dt, mover.is_walking(), speed);
        }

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
        let (px, py) = self.movers.leader().position();
        let (rw, rh) = self.room.pixel_size();
        let origin = camera_origin(
            (px * ts + ts / 2.0, py * ts + ts / 2.0),
            (rw as f32, rh as f32),
            (VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32),
        );

        for layer in &self.room.layers_below {
            self.draw_layer(layer, origin);
        }
        self.draw_party(origin);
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
        let leader = self.movers.leader();
        let (fx, fy) = leader.facing_tile();
        let facing_obj = self
            .room
            .objects_at(fx, fy)
            .map(|o| o.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let party: Vec<&str> = self.members.iter().map(|m| m.def.id.as_str()).collect();
        vec![
            format!("room {}", self.room.id),
            format!("party {} (F2: leader)", party.join(" > ")),
            format!(
                "tile {:?} facing {:?} -> {}",
                leader.tile,
                leader.facing,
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

    /// Draws the party sorted by height on screen, so whoever is lower
    /// overlaps whoever is higher. On the same row the leader is on top.
    fn draw_party(&self, origin: (f32, f32)) {
        let ts = self.room.tile_size as f32;
        let mut order: Vec<usize> = (0..self.members.len()).collect();
        order.sort_by(|&a, &b| {
            let ya = self.movers.slots[a].position().1;
            let yb = self.movers.slots[b].position().1;
            ya.total_cmp(&yb).then(b.cmp(&a))
        });
        for i in order {
            let (member, mover) = (&self.members[i], &self.movers.slots[i]);
            let (px, py) = mover.position();
            draw_character(
                self.sprites.loaded(&member.sprite_name()),
                member.anim.walking(),
                mover.facing,
                member.anim.time,
                (px * ts - origin.0).round(),
                (py * ts - origin.1).round(),
                ts,
            );
        }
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

/// Loads the starting party's character files. An empty party gets one
/// placeholder member so there is always someone to control.
fn load_members(game_dir: &Path, ids: &[String]) -> Vec<Member> {
    let ids: Vec<String> = if ids.is_empty() {
        log::warn!("game.ron: 'party' boş / party is empty, using a placeholder");
        vec!["player".to_string()]
    } else {
        ids.to_vec()
    };
    ids.iter()
        .map(|id| {
            let def = CharacterDef::load(game_dir, id).unwrap_or_else(|e| {
                log::error!("{e}");
                CharacterDef::fallback(id)
            });
            Member {
                outfit: def.outfit.clone(),
                def,
                anim: AnimClock::default(),
            }
        })
        .collect()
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
