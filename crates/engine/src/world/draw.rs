//! Drawing for [`Explore`]. A child module can use the private fields of
//! its parent's types, so this `impl` block lives in its own file.

use data::room::TileLayer;
use data::ObjectKind;
use macroquad::prelude::*;

use super::camera::camera_origin;
use super::{Explore, Transition, FADE_TIME};
use crate::assets::draw_missing;
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::sprites::draw_character;

/// One character to draw, before sorting by height.
struct Drawn<'a> {
    y: f32,
    /// Breaks ties: higher draws later (on top). The leader gets the highest.
    order: usize,
    sprite: &'a str,
    walking: bool,
    facing: data::Dir,
    time: f32,
    x: f32,
}

impl Explore {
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
        self.draw_characters(origin);
        for layer in &self.room.layers_above {
            self.draw_layer(layer, origin);
        }
        if debug {
            self.draw_debug_world(origin);
        }
        self.draw_fade();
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

    /// Party and NPCs sorted by height on screen, so whoever is lower
    /// overlaps whoever is higher.
    fn draw_characters(&self, origin: (f32, f32)) {
        let ts = self.room.tile_size as f32;
        let n = self.members.len();
        let mut list: Vec<Drawn> = Vec::new();
        for (i, (member, mover)) in self.members.iter().zip(&self.movers.slots).enumerate() {
            let (x, y) = mover.position();
            list.push(Drawn {
                y,
                order: 1000 + n - i,
                sprite: &member.sprite,
                walking: member.anim.walking(),
                facing: mover.facing,
                time: member.anim.time,
                x,
            });
        }
        for (id, npc) in &self.npcs {
            if self.hidden.contains(id) {
                continue;
            }
            let (x, y) = npc.mover.position();
            list.push(Drawn {
                y,
                order: 0,
                sprite: &npc.sprite,
                walking: npc.anim.walking(),
                facing: npc.mover.facing,
                time: npc.anim.time,
                x,
            });
        }
        list.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.order.cmp(&b.order)));
        for d in list {
            draw_character(
                self.sprites.loaded(d.sprite),
                d.walking,
                d.facing,
                d.time,
                (d.x * ts - origin.0).round(),
                (d.y * ts - origin.1).round(),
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
            let mut color = match o.kind {
                ObjectKind::Door => YELLOW,
                ObjectKind::Spawn => SKYBLUE,
                ObjectKind::Npc => GREEN,
                _ if o.is_solid() => ORANGE,
                _ => LIGHTGRAY,
            };
            if self.hidden.contains(&o.id) {
                color.a = 0.35;
            }
            let (rx, ry) = match self.npcs.get(&o.id) {
                Some(npc) => (npc.mover.tile.0, npc.mover.tile.1),
                None => (o.rect.x, o.rect.y),
            };
            let x = rx as f32 * ts - origin.0;
            let y = ry as f32 * ts - origin.1;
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

/// Tile index range `[start, end)` visible on one axis.
fn visible_range(origin: f32, tile: f32, view: f32, count: u32) -> (u32, u32) {
    let start = (origin / tile).floor().max(0.0) as u32;
    let end = ((origin + view) / tile).ceil().max(0.0) as u32;
    (start.min(count), end.min(count))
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
}
