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
    // 1 altın = 10 gümüş (the smallest unit).
    assert_eq!(
        split_money(255, &config.currency),
        [("altın".to_string(), 25), ("gumus".to_string(), 5)]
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

#[test]
fn demo_translations_are_complete() {
    use story::ast::StmtKind;

    let dir = demo_dir();
    let config = GameConfig::load(&dir).unwrap();
    assert_eq!(
        data::lang::available_locales(&dir, &config),
        ["tr-tr", "en-us"]
    );
    let en = data::lang::load_table(&dir, "en-us");
    let tr = data::lang::load_table(&dir, "tr-tr");

    // Every dialogue line and choice has a #line id with an English text.
    let mut line_ids = std::collections::HashSet::new();
    for entry in std::fs::read_dir(dir.join("story")).unwrap() {
        let path = entry.unwrap().path();
        let src = std::fs::read_to_string(&path).unwrap();
        let mut program = story::Program::default();
        story::parse_file(&mut program, &path.display().to_string(), &src).unwrap();
        for stmt in program.blocks.iter().flatten() {
            let ids: Vec<Option<&String>> = match &stmt.kind {
                StmtKind::Say { line_id, .. } => vec![line_id.as_ref()],
                StmtKind::Menu(choices) => choices.iter().map(|c| c.line_id.as_ref()).collect(),
                _ => continue,
            };
            for id in ids {
                let id = id
                    .unwrap_or_else(|| panic!("{}:{}: no #line id", path.display(), stmt.pos.line));
                assert!(en.contains_key(id), "en-us: no translation for {id}");
                line_ids.insert(id.clone());
            }
        }
    }
    assert!(line_ids.len() > 50);

    // Both ui.ron files name the same things.
    // (Script line ids exist only in the target language.)
    let mut en_keys: Vec<&String> = en.keys().filter(|k| !line_ids.contains(*k)).collect();
    let mut tr_keys: Vec<&String> = tr.keys().collect();
    en_keys.sort();
    tr_keys.sort();
    assert_eq!(en_keys, tr_keys);

    // The pond sign has a face per language.
    for l in ["tr-tr", "en-us"] {
        assert!(dir
            .join(format!("assets/sprites/tabela-default.sprite.{l}.png"))
            .exists());
    }
}

#[test]
fn demo_audio_files_exist() {
    use story::ast::StmtKind;

    let dir = demo_dir();
    let exists = |kind: &str, id: &str| {
        ["ogg", "wav"]
            .iter()
            .any(|ext| dir.join(format!("assets/audio/{kind}/{id}.{ext}")).exists())
    };
    let mut used = Vec::new();
    for entry in std::fs::read_dir(dir.join("rooms")).unwrap() {
        let id = entry
            .unwrap()
            .path()
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        let room = tiled::load_room(&dir, &id).unwrap();
        let music = room
            .properties_str("music")
            .unwrap_or_else(|| panic!("{id}: no music"));
        used.push(("music", music));
    }
    for entry in std::fs::read_dir(dir.join("story")).unwrap() {
        let path = entry.unwrap().path();
        let mut program = story::Program::default();
        let src = std::fs::read_to_string(&path).unwrap();
        story::parse_file(&mut program, "x", &src).unwrap();
        for stmt in program.blocks.iter().flatten() {
            match &stmt.kind {
                StmtKind::Music(id) => used.push(("music", id.clone())),
                StmtKind::Sfx(id) => used.push(("sfx", id.clone())),
                _ => {}
            }
        }
    }
    assert!(used.len() >= 5, "{used:?}");
    for (kind, id) in used {
        assert!(exists(kind, &id), "missing {kind}/{id}");
    }
}

/// Every `bg` has an image, and every character shown in a `novel:` block
/// (or with `show x fullbody`) has a neutral full-body image to fall back on.
#[test]
fn demo_novel_images_exist() {
    use story::ast::{ShowKind, Stmt, StmtKind};

    let dir = demo_dir();
    let mut program = story::Program::default();
    for entry in std::fs::read_dir(dir.join("story")).unwrap() {
        let path = entry.unwrap().path();
        let src = std::fs::read_to_string(&path).unwrap();
        story::parse_file(&mut program, &path.display().to_string(), &src).unwrap();
    }
    // Walks a block; `in_novel` is true inside a `novel:` block.
    fn walk(program: &story::Program, block: &[Stmt], in_novel: bool, out: &mut Vec<String>) {
        for stmt in block {
            match &stmt.kind {
                StmtKind::Bg(name) => out.push(format!("assets/backgrounds/{name}.png")),
                StmtKind::Show { who, kind, .. }
                    if *kind == ShowKind::Fullbody || (in_novel && *kind == ShowKind::Auto) =>
                {
                    out.push(format!("assets/fullbody/{who}/neutral.png"));
                }
                StmtKind::Novel(b) => walk(program, &program.blocks[*b], true, out),
                _ => {}
            }
        }
    }
    let mut used = Vec::new();
    for block in &program.blocks {
        walk(&program, block, false, &mut used);
    }
    assert!(used.len() >= 4);
    for file in used {
        assert!(dir.join(&file).exists(), "missing {file}");
    }
}
