//! Loads Tiled maps (`.tmj`, JSON export) into a [`Room`].
//!
//! Supported: orthogonal, finite maps; tile layers in CSV (array) format;
//! tilesets embedded in the map or external as `.tsj` (JSON).
//! Not supported (clear error): infinite maps, base64/compressed layers,
//! `.tsx` (XML) tilesets, image-collection tilesets.
//! Tile flip/rotate flags are ignored for now.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::room::{
    prop_str, ObjectKind, PropValue, Properties, Room, RoomObject, TileLayer, TileRect, Tileset,
};
use crate::DataError;

/// Top bits of a Tiled gid store flip/rotate flags; the rest is the tile id.
const GID_MASK: u32 = 0x0FFF_FFFF;

// ---- Raw JSON shapes. Only the fields we use; serde ignores the rest. ----

#[derive(Deserialize)]
struct TmjMap {
    width: u32,
    height: u32,
    tilewidth: u32,
    tileheight: u32,
    #[serde(default)]
    infinite: bool,
    #[serde(default)]
    orientation: String,
    #[serde(default)]
    layers: Vec<TmjLayer>,
    #[serde(default)]
    tilesets: Vec<TmjTileset>,
    #[serde(default)]
    properties: Vec<TmjProperty>,
}

// `tag = "type"` picks the variant from the JSON `"type"` field, e.g.
// `{"type": "tilelayer", ...}` becomes `TmjLayer::Tile { .. }`.
#[derive(Deserialize)]
#[serde(tag = "type")]
enum TmjLayer {
    #[serde(rename = "tilelayer")]
    Tile {
        name: String,
        #[serde(default)]
        data: Option<TmjTileData>,
        #[serde(default)]
        encoding: Option<String>,
        #[serde(default = "yes")]
        visible: bool,
    },
    #[serde(rename = "objectgroup")]
    Objects {
        name: String,
        #[serde(default)]
        objects: Vec<TmjObject>,
    },
    // Image layers, group layers and anything newer.
    #[serde(other)]
    Unsupported,
}

// `untagged` tries each variant in order: an array of numbers, else a string.
#[derive(Deserialize)]
#[serde(untagged)]
enum TmjTileData {
    Csv(Vec<u32>),
    // Only matched to give a helpful error; the content is never decoded.
    #[allow(dead_code)]
    Encoded(String),
}

#[derive(Deserialize)]
struct TmjObject {
    id: u32,
    #[serde(default)]
    class: String,
    /// Older Tiled versions call `class` `type`.
    #[serde(default, rename = "type")]
    old_type: String,
    x: f32,
    y: f32,
    #[serde(default)]
    width: f32,
    #[serde(default)]
    height: f32,
    #[serde(default)]
    gid: Option<u32>,
    #[serde(default)]
    point: bool,
    #[serde(default)]
    properties: Vec<TmjProperty>,
}

#[derive(Deserialize)]
struct TmjProperty {
    name: String,
    value: serde_json::Value,
}

/// Used both for tilesets inside the map and for external `.tsj` files.
#[derive(Deserialize)]
struct TmjTileset {
    #[serde(default)]
    firstgid: Option<u32>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    image: Option<String>,
    #[serde(default)]
    tilewidth: u32,
    #[serde(default)]
    tileheight: u32,
    #[serde(default)]
    columns: u32,
    #[serde(default)]
    tilecount: u32,
    #[serde(default)]
    margin: u32,
    #[serde(default)]
    spacing: u32,
}

fn yes() -> bool {
    true
}

// ---- Loading ----

/// Path of a room file inside a game folder.
pub fn room_path(game_dir: &Path, room_id: &str) -> PathBuf {
    game_dir.join("rooms").join(format!("{room_id}.tmj"))
}

/// Loads `<game_dir>/rooms/<room_id>.tmj` and its external tilesets.
pub fn load_room(game_dir: &Path, room_id: &str) -> Result<Room, DataError> {
    let path = room_path(game_dir, room_id);
    let src = crate::vfs::read_to_string(&path).map_err(|source| DataError::Io {
        path: path.clone(),
        source,
    })?;
    parse_room(&src, &path, room_id, &|p| crate::vfs::read_to_string(p))
}

/// Parses `.tmj` text. `read_file` loads external tilesets; tests pass a fake.
///
/// `&dyn Fn(..)` is a trait object: "any function with this signature",
/// chosen at runtime. It keeps this function non-generic and lets tests
/// swap the file system for an in-memory map.
pub fn parse_room(
    src: &str,
    path: &Path,
    room_id: &str,
    read_file: &dyn Fn(&Path) -> io::Result<String>,
) -> Result<Room, DataError> {
    let map: TmjMap = serde_json::from_str(src).map_err(|e| DataError::from_json(path, e))?;

    if map.infinite {
        return Err(DataError::tiled(
            path,
            "sonsuz harita desteklenmiyor; Tiled'da Map > Map Properties > Infinite kapatın / \
             infinite maps are not supported; turn off Infinite in Map Properties",
        ));
    }
    if !map.orientation.is_empty() && map.orientation != "orthogonal" {
        return Err(DataError::tiled(
            path,
            format!(
                "yalnızca 'orthogonal' harita desteklenir / only orthogonal maps are supported (found '{}')",
                map.orientation
            ),
        ));
    }
    if map.tilewidth != map.tileheight {
        log::warn!(
            "{}: kareler kare değil ({}×{}); genişlik kullanılıyor / tiles are not square, using width",
            path.display(),
            map.tilewidth,
            map.tileheight
        );
    }

    let base_dir = path.parent().unwrap_or(Path::new(""));
    let tilesets = map
        .tilesets
        .into_iter()
        .map(|ts| resolve_tileset(ts, base_dir, path, read_file))
        .collect::<Result<Vec<_>, _>>()?;

    let cells = (map.width * map.height) as usize;
    let tile_size = map.tilewidth;
    let mut room = Room::empty(room_id, map.width, map.height, tile_size);
    room.tilesets = tilesets;
    room.properties = convert_props(map.properties);

    for layer in map.layers {
        match layer {
            TmjLayer::Tile {
                name,
                data,
                encoding,
                visible,
            } => {
                let tiles = tile_data(data, encoding, cells, &name, path)?;
                match name.as_str() {
                    "collision" => {
                        for (blocked, gid) in room.collision.iter_mut().zip(&tiles) {
                            *blocked |= *gid != 0;
                        }
                    }
                    _ if !visible => {}
                    "above" => room.layers_above.push(TileLayer { name, tiles }),
                    other => {
                        if other != "ground" && other != "decor" {
                            log::warn!(
                                "{}: bilinmeyen tile katmanı '{other}', karakterlerin altına çiziliyor / \
                                 unknown tile layer, drawn below characters",
                                path.display()
                            );
                        }
                        room.layers_below.push(TileLayer { name, tiles });
                    }
                }
            }
            TmjLayer::Objects { name, objects } => {
                if name == "collision" {
                    for o in &objects {
                        let r = object_rect(o, tile_size);
                        for ty in r.y..r.y + r.h as i32 {
                            for tx in r.x..r.x + r.w as i32 {
                                if room.in_bounds(tx, ty) {
                                    room.collision[(ty as u32 * map.width + tx as u32) as usize] =
                                        true;
                                }
                            }
                        }
                    }
                } else {
                    if name != "objects" {
                        log::warn!(
                            "{}: nesne katmanı '{name}' 'objects' olarak okunuyor / \
                             object layer read as 'objects'",
                            path.display()
                        );
                    }
                    for o in objects {
                        room.objects.push(convert_object(o, tile_size, path));
                    }
                }
            }
            TmjLayer::Unsupported => log::warn!(
                "{}: desteklenmeyen katman türü atlandı (resim/grup) / unsupported layer type skipped",
                path.display()
            ),
        }
    }

    check_objects(&room, path);
    Ok(room)
}

fn tile_data(
    data: Option<TmjTileData>,
    encoding: Option<String>,
    cells: usize,
    layer: &str,
    path: &Path,
) -> Result<Vec<u32>, DataError> {
    let tiles = match data {
        Some(TmjTileData::Csv(v)) => v,
        Some(TmjTileData::Encoded(_)) => {
            return Err(DataError::tiled(
                path,
                format!(
                "katman '{layer}': '{}' kodlaması desteklenmiyor; Tiled'da Map > Map Properties > \
                     Tile Layer Format = CSV seçin / encoding not supported, use CSV",
                encoding.unwrap_or_default()
            ),
            ))
        }
        None => vec![0; cells],
    };
    let found = tiles.len();
    if found != cells {
        return Err(DataError::tiled(
            path,
            format!(
                "katman '{layer}': {cells} kare bekleniyordu, {found} bulundu / \
                 expected {cells} tiles, found {found}"
            ),
        ));
    }
    Ok(tiles.into_iter().map(|gid| gid & GID_MASK).collect())
}

fn resolve_tileset(
    ts: TmjTileset,
    base_dir: &Path,
    map_path: &Path,
    read_file: &dyn Fn(&Path) -> io::Result<String>,
) -> Result<Tileset, DataError> {
    let first_gid = ts.firstgid.unwrap_or(1);
    let Some(source) = ts.source else {
        return finish_tileset(ts, first_gid, base_dir, map_path);
    };

    let ext_path = base_dir.join(&source);
    if source.ends_with(".tsx") {
        return Err(DataError::tiled(
            map_path,
            format!(
                "'{source}': XML tileset (.tsx) desteklenmiyor; tileset'i .tsj olarak dışa aktarın \
                 veya haritaya gömün / XML tilesets are not supported, export as .tsj or embed it"
            ),
        ));
    }
    let src = read_file(&ext_path).map_err(|source| DataError::Io {
        path: ext_path.clone(),
        source,
    })?;
    let ext: TmjTileset =
        serde_json::from_str(&src).map_err(|e| DataError::from_json(&ext_path, e))?;
    let ext_dir = ext_path.parent().unwrap_or(Path::new(""));
    finish_tileset(ext, first_gid, ext_dir, &ext_path)
}

fn finish_tileset(
    ts: TmjTileset,
    first_gid: u32,
    image_base: &Path,
    file: &Path,
) -> Result<Tileset, DataError> {
    let Some(image) = ts.image else {
        return Err(DataError::tiled(
            file,
            format!(
                "tileset '{}': tek resimli olmalı; resim koleksiyonu desteklenmiyor / \
                 must be based on a single image, image collections are not supported",
                ts.name
            ),
        ));
    };
    Ok(Tileset {
        name: ts.name,
        first_gid,
        image: image_base.join(image),
        tile_width: ts.tilewidth,
        tile_height: ts.tileheight,
        columns: ts.columns,
        tile_count: ts.tilecount,
        margin: ts.margin,
        spacing: ts.spacing,
    })
}

/// Pixel rectangle → tile rectangle.
///
/// Rectangles are rounded to the nearest tile so slightly misplaced objects
/// still land where the author meant. Points use the tile they fall in.
fn object_rect(o: &TmjObject, tile_size: u32) -> TileRect {
    let ts = tile_size.max(1) as f32;
    if o.point || (o.width == 0.0 && o.height == 0.0) {
        return TileRect {
            x: (o.x / ts).floor() as i32,
            y: (o.y / ts).floor() as i32,
            w: 1,
            h: 1,
        };
    }
    // Tile objects are anchored at their bottom-left corner.
    let top = if o.gid.is_some() { o.y - o.height } else { o.y };
    TileRect {
        x: (o.x / ts).round() as i32,
        y: (top / ts).round() as i32,
        w: ((o.width / ts).round() as u32).max(1),
        h: ((o.height / ts).round() as u32).max(1),
    }
}

fn convert_props(raw: Vec<TmjProperty>) -> Properties {
    raw.into_iter()
        .filter_map(|p| {
            let v = match p.value {
                serde_json::Value::Bool(b) => PropValue::Bool(b),
                serde_json::Value::Number(n) => match n.as_i64() {
                    Some(i) => PropValue::Int(i),
                    None => PropValue::Float(n.as_f64()?),
                },
                serde_json::Value::String(s) => PropValue::String(s),
                // Class / object properties are not used yet.
                _ => return None,
            };
            Some((p.name, v))
        })
        .collect()
}

fn convert_object(o: TmjObject, tile_size: u32, path: &Path) -> RoomObject {
    let rect = object_rect(&o, tile_size);
    let tiled_id = o.id;
    let class = if o.class.is_empty() {
        o.old_type
    } else {
        o.class
    };
    let properties = convert_props(o.properties);

    let id = match prop_str(&properties, "id") {
        Some(id) if !id.is_empty() => id.to_string(),
        _ => {
            log::warn!(
                "{}: Tiled nesnesi #{tiled_id} için 'id' property'si yok / object has no 'id' property",
                path.display()
            );
            format!("_tiled{tiled_id}")
        }
    };

    // `kind` property wins; Tiled's own Class field is accepted as a shortcut.
    let kind_str = prop_str(&properties, "kind").unwrap_or(class.as_str());
    let kind = if kind_str.is_empty() {
        ObjectKind::Decor
    } else {
        ObjectKind::parse(kind_str).unwrap_or_else(|| {
            log::warn!(
                "{}: nesne '{id}': bilinmeyen kind '{kind_str}', 'decor' sayılıyor / unknown kind, using decor",
                path.display()
            );
            ObjectKind::Decor
        })
    };

    RoomObject {
        id,
        kind,
        rect,
        properties,
    }
}

/// Non-fatal checks; `deltaslop check` will turn these into errors later.
fn check_objects(room: &Room, path: &Path) {
    let mut seen = HashSet::new();
    for o in &room.objects {
        if !seen.insert(o.id.as_str()) {
            log::warn!(
                "{}: nesne id'si '{}' birden fazla kez kullanılmış / duplicate object id",
                path.display(),
                o.id
            );
        }
        if o.kind == ObjectKind::Door && o.door_target().is_none() {
            log::warn!(
                "{}: kapı '{}' için target_room/target_spawn eksik / door is missing target_room/target_spawn",
                path.display(),
                o.id
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::DoorTarget;
    use crate::Dir;

    fn no_files(p: &Path) -> io::Result<String> {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            p.display().to_string(),
        ))
    }

    fn parse(src: &str) -> Result<Room, DataError> {
        parse_room(src, Path::new("rooms/test.tmj"), "test", &no_files)
    }

    /// A 3×2 map with an embedded tileset.
    const MAP: &str = r#"{
        "width": 3, "height": 2, "tilewidth": 32, "tileheight": 32,
        "orientation": "orthogonal", "infinite": false,
        "properties": [{"name": "music", "type": "string", "value": "bahce"}],
        "tilesets": [{
            "firstgid": 1, "name": "plain", "image": "../assets/tilesets/plain.png",
            "tilewidth": 32, "tileheight": 32, "columns": 4, "tilecount": 8,
            "imagewidth": 128, "imageheight": 64, "margin": 0, "spacing": 0
        }],
        "layers": [
            {"type": "tilelayer", "name": "ground", "width": 3, "height": 2,
             "data": [1, 1, 1, 1, 1, 2147483649]},
            {"type": "tilelayer", "name": "collision", "width": 3, "height": 2,
             "visible": false, "data": [0, 3, 0, 0, 0, 0]},
            {"type": "tilelayer", "name": "above", "width": 3, "height": 2,
             "data": [0, 0, 0, 5, 0, 0]},
            {"type": "objectgroup", "name": "objects", "objects": [
                {"id": 1, "x": 64, "y": 0, "width": 32, "height": 32,
                 "properties": [
                    {"name": "id", "type": "string", "value": "kapi"},
                    {"name": "kind", "type": "string", "value": "door"},
                    {"name": "target_room", "type": "string", "value": "ev"},
                    {"name": "target_spawn", "type": "string", "value": "ic"}]},
                {"id": 2, "x": 48, "y": 48, "point": true, "class": "spawn",
                 "properties": [
                    {"name": "id", "type": "string", "value": "giris"},
                    {"name": "facing", "type": "string", "value": "up"}]},
                {"id": 3, "x": 0, "y": 31.5, "width": 32, "height": 32}
            ]},
            {"type": "imagelayer", "name": "sky"}
        ]
    }"#;

    #[test]
    fn parses_layers_collision_and_objects() {
        let room = parse(MAP).unwrap();
        assert_eq!((room.width, room.height, room.tile_size), (3, 2, 32));
        assert_eq!(
            room.properties.get("music"),
            Some(&PropValue::String("bahce".into()))
        );

        assert_eq!(room.layers_below.len(), 1);
        // Flip flag in the high bit is stripped.
        assert_eq!(room.layers_below[0].tiles[5], 1);
        assert_eq!(room.layers_above[0].tiles[3], 5);

        assert!(room.is_blocked(1, 0));
        assert!(!room.is_blocked(0, 0));

        assert_eq!(
            room.object("kapi").unwrap().door_target(),
            Some(DoorTarget {
                room: "ev".into(),
                spawn: "ic".into()
            })
        );
        // Point at (48, 48) is inside tile (1, 1); kind taken from Class.
        assert_eq!(room.spawn("giris"), Some(((1, 1), Dir::Up)));

        // Object without id gets a generated one; y=31.5 rounds to row 1.
        let anon = room.object("_tiled3").unwrap();
        assert_eq!(anon.kind, ObjectKind::Decor);
        assert_eq!(
            anon.rect,
            TileRect {
                x: 0,
                y: 1,
                w: 1,
                h: 1
            }
        );
    }

    #[test]
    fn resolves_tileset_image_relative_to_map() {
        let room = parse(MAP).unwrap();
        assert_eq!(
            room.tilesets[0].image,
            PathBuf::from("rooms/../assets/tilesets/plain.png")
        );
    }

    #[test]
    fn loads_external_tsj() {
        let map = r#"{"width": 1, "height": 1, "tilewidth": 16, "tileheight": 16,
            "tilesets": [{"firstgid": 10, "source": "../assets/tilesets/t.tsj"}],
            "layers": []}"#;
        let files = |p: &Path| -> io::Result<String> {
            assert_eq!(p, Path::new("rooms/../assets/tilesets/t.tsj"));
            Ok(
                r#"{"name": "t", "image": "t.png", "tilewidth": 16, "tileheight": 16,
                   "columns": 2, "tilecount": 4}"#
                    .into(),
            )
        };
        let room = parse_room(map, Path::new("rooms/x.tmj"), "x", &files).unwrap();
        let ts = &room.tilesets[0];
        assert_eq!(ts.first_gid, 10);
        assert_eq!(ts.image, PathBuf::from("rooms/../assets/tilesets/t.png"));
    }

    #[test]
    fn rejects_unsupported_features() {
        let tsx = r#"{"width": 1, "height": 1, "tilewidth": 32, "tileheight": 32,
            "tilesets": [{"firstgid": 1, "source": "a.tsx"}], "layers": []}"#;
        assert!(parse(tsx).unwrap_err().to_string().contains(".tsx"));

        let infinite = r#"{"width": 1, "height": 1, "tilewidth": 32, "tileheight": 32,
            "infinite": true, "layers": []}"#;
        assert!(parse(infinite)
            .unwrap_err()
            .to_string()
            .contains("Infinite"));

        let base64 = r#"{"width": 1, "height": 1, "tilewidth": 32, "tileheight": 32,
            "layers": [{"type": "tilelayer", "name": "ground", "encoding": "base64",
                        "data": "AQAAAA=="}]}"#;
        assert!(parse(base64).unwrap_err().to_string().contains("CSV"));

        let short = r#"{"width": 2, "height": 1, "tilewidth": 32, "tileheight": 32,
            "layers": [{"type": "tilelayer", "name": "ground", "data": [1]}]}"#;
        assert!(parse(short).is_err());
    }

    #[test]
    fn json_error_has_position() {
        let err = parse("{\n  \"width\": 1,\n  oops\n}").unwrap_err();
        match err {
            DataError::Json { line, .. } => assert_eq!(line, 3),
            other => panic!("unexpected: {other:?}"),
        }
    }
}
