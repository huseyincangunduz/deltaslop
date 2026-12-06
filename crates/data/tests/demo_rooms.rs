//! Keeps `games/demo` valid: every room loads and every door leads to an
//! existing spawn.

use std::path::PathBuf;

use data::{tiled, GameConfig, ObjectKind};

fn demo_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../games/demo")
}

#[test]
fn demo_rooms_load_and_doors_connect() {
    let dir = demo_dir();
    let config = GameConfig::load(&dir).unwrap();
    let start = tiled::load_room(&dir, &config.start_room).unwrap();
    assert!(start.spawn(&config.start_spawn).is_some());

    for entry in std::fs::read_dir(dir.join("rooms")).unwrap() {
        let path = entry.unwrap().path();
        let id = path.file_stem().unwrap().to_str().unwrap().to_string();
        let room = tiled::load_room(&dir, &id).unwrap();
        assert_eq!(room.tile_size, config.tile_size, "room {id}");
        for ts in &room.tilesets {
            assert!(
                ts.image.exists(),
                "room {id}: missing {}",
                ts.image.display()
            );
        }
        for door in room.objects.iter().filter(|o| o.kind == ObjectKind::Door) {
            let target = door.door_target().expect("door without target");
            let other = tiled::load_room(&dir, &target.room).unwrap();
            let (tile, _) = other
                .spawn(&target.spawn)
                .unwrap_or_else(|| panic!("{id}/{}: no spawn {}", door.id, target.spawn));
            assert!(
                !other.is_blocked(tile.0, tile.1),
                "{id}/{}: spawn is on a blocked tile",
                door.id
            );
        }
    }
}

#[test]
fn demo_party_characters_and_sprites_load() {
    use data::sprite::{sprite_paths, SpriteSheet};
    use data::{CharacterDef, Dir};

    let dir = demo_dir();
    let config = GameConfig::load(&dir).unwrap();
    assert!(config.party.len() >= 3, "M2 demo needs a 3-person party");
    for id in &config.party {
        assert!(
            data::character::character_path(&dir, id).exists(),
            "missing character file for {id}"
        );
        let def = CharacterDef::load(&dir, id).unwrap();
        let (png, ron) = sprite_paths(&dir.join("assets/sprites"), &def.sprite_name(&def.outfit));
        assert!(png.exists(), "{}", png.display());
        let sheet = SpriteSheet::load(&ron).unwrap();
        for d in Dir::ALL {
            let walk = sheet.character_animation(true, d).unwrap();
            assert!(walk.fps > 0.0, "{id}: no walk animation for {d:?}");
        }
    }
}

#[test]
fn demo_scripts_parse_without_errors() {
    let story_dir = demo_dir().join("story");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&story_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "story") {
            let src = std::fs::read_to_string(&path).unwrap();
            files.push((path.display().to_string(), src));
        }
    }
    assert!(!files.is_empty());
    let (program, errors) = story::parse_files(&files);
    assert!(errors.is_empty(), "{errors:#?}");

    // Every label a room object or room property points to exists.
    let dir = demo_dir();
    for entry in std::fs::read_dir(dir.join("rooms")).unwrap() {
        let path = entry.unwrap().path();
        let id = path.file_stem().unwrap().to_str().unwrap().to_string();
        let room = tiled::load_room(&dir, &id).unwrap();
        for label in ["on_load", "ambient"]
            .iter()
            .filter_map(|p| room.properties_str(p))
        {
            assert!(
                program.labels.contains_key(&label),
                "{id}: no label {label}"
            );
        }
        for o in &room.objects {
            for prop in ["on_interact", "on_enter", "on_touch", "ambient"] {
                if let Some(label) = o.prop(prop) {
                    assert!(
                        program.labels.contains_key(label),
                        "{id}/{}: no label {label}",
                        o.id
                    );
                }
            }
            if let Some(cond) = o.prop("condition") {
                story::parse_expr("condition", cond).unwrap();
            }
        }
    }
}

#[test]
fn demo_save_setup() {
    use data::{split_money, CharacterDef, GameState, SavePolicy};

    let dir = demo_dir();
    let config = GameConfig::load(&dir).unwrap();
    assert_eq!(config.save_mode, SavePolicy::Anywhere);
    assert!(config.save_slots >= 1);
    assert_eq!(
        split_money(250, &config.currency),
        [("altın".to_string(), 250)]
    );

    // Both rooms have a save point with a sprite; the house forbids menu saves.
    for id in ["bahce", "ev"] {
        let room = tiled::load_room(&dir, id).unwrap();
        let point = room
            .objects
            .iter()
            .find(|o| o.kind == ObjectKind::SavePoint)
            .unwrap_or_else(|| panic!("{id}: no save point"));
        let sprite = point.prop("sprite").unwrap();
        assert!(dir
            .join(format!("assets/sprites/{sprite}.sprite.png"))
            .exists());
    }
    let ev = tiled::load_room(&dir, "ev").unwrap();
    assert_eq!(
        ev.properties.get("save_allowed"),
        Some(&data::room::PropValue::Bool(false))
    );

    // Character files give starting stats to a new game.
    let state = GameState::new_game(&config, &CharacterDef::load_all(&dir));
    assert_eq!(state.members["bora"].max_hp, 30);
    assert_eq!(state.members["deniz"].hp, 20);
}
