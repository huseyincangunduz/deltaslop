//! Room model: what the engine needs from a Tiled map, independent of the
//! Tiled file format. `tiled.rs` builds it from `.tmj` files.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::Dir;

/// A custom property value from Tiled.
#[derive(Debug, Clone, PartialEq)]
pub enum PropValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
}

pub type Properties = HashMap<String, PropValue>;

/// Looks up a string property. Non-string values are not converted.
pub fn prop_str<'a>(props: &'a Properties, name: &str) -> Option<&'a str> {
    match props.get(name) {
        Some(PropValue::String(s)) => Some(s.as_str()),
        _ => None,
    }
}

/// Looks up a bool property; missing or non-bool values give `false`.
pub fn prop_bool(props: &Properties, name: &str) -> bool {
    matches!(props.get(name), Some(PropValue::Bool(true)))
}

/// An area on the grid, in tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl TileRect {
    pub fn contains(&self, tx: i32, ty: i32) -> bool {
        tx >= self.x && ty >= self.y && tx < self.x + self.w as i32 && ty < self.y + self.h as i32
    }
}

/// The `kind` property of a room object (DESIGN.md §4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ObjectKind {
    Npc,
    Item,
    Sign,
    Door,
    Trigger,
    SavePoint,
    #[default]
    Decor,
    Spawn,
}

impl ObjectKind {
    pub fn parse(s: &str) -> Option<ObjectKind> {
        Some(match s {
            "npc" => ObjectKind::Npc,
            "item" => ObjectKind::Item,
            "sign" => ObjectKind::Sign,
            "door" => ObjectKind::Door,
            "trigger" => ObjectKind::Trigger,
            "save_point" => ObjectKind::SavePoint,
            "decor" => ObjectKind::Decor,
            "spawn" => ObjectKind::Spawn,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoomObject {
    /// Unique inside the room. Full reference: `room_id/object_id`.
    pub id: String,
    pub kind: ObjectKind,
    pub rect: TileRect,
    /// All custom properties, including the ones with dedicated accessors.
    pub properties: Properties,
}

/// Where a door leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoorTarget {
    pub room: String,
    pub spawn: String,
}

impl RoomObject {
    /// A string property, e.g. `on_interact`.
    pub fn prop(&self, name: &str) -> Option<&str> {
        prop_str(&self.properties, name).filter(|s| !s.is_empty())
    }

    /// Blocks movement. Spawns never block, whatever their properties say.
    pub fn is_solid(&self) -> bool {
        self.kind != ObjectKind::Spawn && prop_bool(&self.properties, "solid")
    }

    /// `facing` property; `down` when missing or invalid.
    pub fn facing(&self) -> Dir {
        prop_str(&self.properties, "facing")
            .and_then(Dir::parse)
            .unwrap_or_default()
    }

    /// Target of a `door` object, if both `target_room` and `target_spawn` are set.
    pub fn door_target(&self) -> Option<DoorTarget> {
        if self.kind != ObjectKind::Door {
            return None;
        }
        Some(DoorTarget {
            room: prop_str(&self.properties, "target_room")?.to_string(),
            spawn: prop_str(&self.properties, "target_spawn")?.to_string(),
        })
    }
}

/// A tileset image cut into equal tiles.
#[derive(Debug, Clone, PartialEq)]
pub struct Tileset {
    pub name: String,
    /// Global tile id of the first tile in this tileset.
    pub first_gid: u32,
    /// Image path, already resolved relative to the file that declared it.
    pub image: PathBuf,
    pub tile_width: u32,
    pub tile_height: u32,
    pub columns: u32,
    pub tile_count: u32,
    pub margin: u32,
    pub spacing: u32,
}

impl Tileset {
    /// Pixel rectangle `(x, y, w, h)` of a tile inside the image, or `None`
    /// if `gid` is not in this tileset.
    pub fn source_rect(&self, gid: u32) -> Option<(u32, u32, u32, u32)> {
        let local = gid.checked_sub(self.first_gid)?;
        if local >= self.tile_count || self.columns == 0 {
            return None;
        }
        let col = local % self.columns;
        let row = local / self.columns;
        Some((
            self.margin + col * (self.tile_width + self.spacing),
            self.margin + row * (self.tile_height + self.spacing),
            self.tile_width,
            self.tile_height,
        ))
    }
}

/// A drawable tile layer. `tiles[y * width + x]` is a global tile id; 0 = empty.
#[derive(Debug, Clone, PartialEq)]
pub struct TileLayer {
    pub name: String,
    pub tiles: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Room {
    pub id: String,
    /// Size in tiles.
    pub width: u32,
    pub height: u32,
    /// Size of one tile in pixels.
    pub tile_size: u32,
    pub tilesets: Vec<Tileset>,
    /// Drawn under the characters, in file order (`ground`, `decor`, ...).
    pub layers_below: Vec<TileLayer>,
    /// Drawn over the characters (`above`).
    pub layers_above: Vec<TileLayer>,
    /// `collision[y * width + x]` is true when the tile cannot be entered.
    pub collision: Vec<bool>,
    pub objects: Vec<RoomObject>,
    pub properties: Properties,
}

impl Room {
    /// An empty, walkable room. Used as a fallback when a room cannot be loaded.
    pub fn empty(id: &str, width: u32, height: u32, tile_size: u32) -> Room {
        Room {
            id: id.to_string(),
            width,
            height,
            tile_size,
            tilesets: Vec::new(),
            layers_below: Vec::new(),
            layers_above: Vec::new(),
            collision: vec![false; (width * height) as usize],
            objects: Vec::new(),
            properties: Properties::new(),
        }
    }

    pub fn in_bounds(&self, tx: i32, ty: i32) -> bool {
        tx >= 0 && ty >= 0 && (tx as u32) < self.width && (ty as u32) < self.height
    }

    /// Outside the map or a collision tile. Ignores objects.
    pub fn is_tile_blocked(&self, tx: i32, ty: i32) -> bool {
        !self.in_bounds(tx, ty) || self.collision[(ty as u32 * self.width + tx as u32) as usize]
    }

    /// Whether a character may step onto this tile: outside the map,
    /// collision tiles and solid objects block.
    pub fn is_blocked(&self, tx: i32, ty: i32) -> bool {
        if !self.in_bounds(tx, ty) {
            return true;
        }
        let i = (ty as u32 * self.width + tx as u32) as usize;
        self.collision[i] || self.objects_at(tx, ty).any(RoomObject::is_solid)
    }

    /// Objects covering a tile.
    ///
    /// Returns `impl Iterator` instead of a `Vec` so callers can stop early
    /// without allocating. The `'_` says the iterator borrows `self`.
    pub fn objects_at(&self, tx: i32, ty: i32) -> impl Iterator<Item = &RoomObject> + '_ {
        self.objects.iter().filter(move |o| o.rect.contains(tx, ty))
    }

    pub fn object(&self, id: &str) -> Option<&RoomObject> {
        self.objects.iter().find(|o| o.id == id)
    }

    /// Tile and facing of a `spawn` object.
    pub fn spawn(&self, id: &str) -> Option<((i32, i32), Dir)> {
        self.objects
            .iter()
            .find(|o| o.kind == ObjectKind::Spawn && o.id == id)
            .map(|o| ((o.rect.x, o.rect.y), o.facing()))
    }

    /// The first `spawn` object in the file, as `(id, tile, facing)`; the
    /// fallback when a named spawn is missing.
    pub fn first_spawn(&self) -> Option<(&str, (i32, i32), Dir)> {
        self.objects
            .iter()
            .find(|o| o.kind == ObjectKind::Spawn)
            .map(|o| (o.id.as_str(), (o.rect.x, o.rect.y), o.facing()))
    }

    /// A non-empty string property of the room itself (`on_load`, `music`...).
    pub fn properties_str(&self, name: &str) -> Option<String> {
        prop_str(&self.properties, name)
            .filter(|s| !s.is_empty())
            .map(String::from)
    }

    /// Size in pixels.
    pub fn pixel_size(&self) -> (u32, u32) {
        (self.width * self.tile_size, self.height * self.tile_size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(id: &str, kind: ObjectKind, x: i32, y: i32, props: &[(&str, PropValue)]) -> RoomObject {
        RoomObject {
            id: id.into(),
            kind,
            rect: TileRect { x, y, w: 1, h: 1 },
            properties: props
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
        }
    }

    #[test]
    fn first_spawn_skips_other_objects() {
        let mut room = Room::empty("r", 4, 3, 32);
        assert_eq!(room.first_spawn(), None);
        room.objects.push(obj("masa", ObjectKind::Decor, 0, 0, &[]));
        room.objects.push(obj(
            "a",
            ObjectKind::Spawn,
            2,
            1,
            &[("facing", PropValue::String("left".into()))],
        ));
        room.objects.push(obj("b", ObjectKind::Spawn, 3, 2, &[]));
        assert_eq!(room.first_spawn(), Some(("a", (2, 1), Dir::Left)));
    }

    #[test]
    fn blocking_rules() {
        let mut room = Room::empty("r", 4, 3, 32);
        room.collision[1] = true; // tile (1, 0)
        room.objects.push(obj(
            "masa",
            ObjectKind::Decor,
            2,
            2,
            &[("solid", PropValue::Bool(true))],
        ));
        room.objects.push(obj(
            "sp",
            ObjectKind::Spawn,
            3,
            2,
            &[("solid", PropValue::Bool(true))],
        ));

        assert!(room.is_blocked(1, 0));
        assert!(room.is_blocked(2, 2));
        assert!(!room.is_blocked(3, 2), "spawns never block");
        assert!(!room.is_blocked(0, 0));
        assert!(room.is_blocked(-1, 0));
        assert!(room.is_blocked(4, 0));
    }

    #[test]
    fn spawn_and_door_lookup() {
        let mut room = Room::empty("r", 4, 4, 32);
        room.objects.push(obj(
            "giris",
            ObjectKind::Spawn,
            1,
            2,
            &[("facing", PropValue::String("up".into()))],
        ));
        room.objects.push(obj(
            "kapi",
            ObjectKind::Door,
            0,
            0,
            &[
                ("target_room", PropValue::String("ev".into())),
                ("target_spawn", PropValue::String("ic".into())),
            ],
        ));
        assert_eq!(room.spawn("giris"), Some(((1, 2), Dir::Up)));
        assert_eq!(room.spawn("kapi"), None, "only spawn objects count");
        assert_eq!(
            room.object("kapi").unwrap().door_target(),
            Some(DoorTarget {
                room: "ev".into(),
                spawn: "ic".into()
            })
        );
    }

    #[test]
    fn tileset_source_rect() {
        let ts = Tileset {
            name: "t".into(),
            first_gid: 5,
            image: PathBuf::new(),
            tile_width: 32,
            tile_height: 32,
            columns: 4,
            tile_count: 8,
            margin: 1,
            spacing: 2,
        };
        assert_eq!(ts.source_rect(5), Some((1, 1, 32, 32)));
        assert_eq!(ts.source_rect(10), Some((1 + 34, 1 + 34, 32, 32)));
        assert_eq!(ts.source_rect(4), None);
        assert_eq!(ts.source_rect(13), None);
    }
}
