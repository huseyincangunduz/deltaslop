//! `deltaslop check <game_dir>`: finds mistakes in a game folder without
//! running it (DESIGN.md §6.3, §10).
//!
//! Errors are things that break the game: scripts or data that do not
//! parse, unknown labels, rooms, spawns, characters or currencies, duplicate
//! `#line` ids, commands that are not allowed on the ambient channel.
//! Warnings are things the engine survives with a fallback: missing images
//! and sounds, untranslated lines, unnamed items.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use data::battle::{EncounterDef, EnemyDef, PatternDef};
use data::lang::{available_locales, localized_candidates, parse_table};
use data::sprite::{sprite_paths, SpriteSheet};
use data::{tiled, vfs, CharacterDef, GameConfig, ObjectKind, Room};
use story::ast::{BlockId, Pos, ShowKind, StmtKind};
use story::Program;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

/// One finding. `at` is `file:line:col`, `file` or empty when the message
/// already carries the place (data parse errors).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub severity: Severity,
    pub at: String,
    pub message: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.severity {
            Severity::Error => "hata / error",
            Severity::Warning => "uyarı / warning",
        };
        if self.at.is_empty() {
            write!(f, "{kind}: {}", self.message)
        } else {
            write!(f, "{kind}: {}: {}", self.at, self.message)
        }
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub issues: Vec<Issue>,
    /// Number of files looked at, for the summary line.
    pub files: usize,
}

impl Report {
    pub fn errors(&self) -> usize {
        self.count(Severity::Error)
    }

    pub fn warnings(&self) -> usize {
        self.count(Severity::Warning)
    }

    fn count(&self, s: Severity) -> usize {
        self.issues.iter().filter(|i| i.severity == s).count()
    }
}

/// Commands that make the player wait; the ambient channel may not use
/// them (DESIGN.md §6.4). Same list as the interpreter's run-time check.
fn ambient_forbidden(kind: &StmtKind) -> Option<&'static str> {
    Some(match kind {
        StmtKind::Say { .. } => "konuşma / say",
        StmtKind::Menu(_) => "menu",
        StmtKind::Novel(_) => "novel",
        StmtKind::Teleport { .. } => "teleport",
        StmtKind::LockInput(_) => "lock_input",
        StmtKind::SavePoint => "save_point",
        StmtKind::Battle { .. } => "battle",
        StmtKind::GameOver => "game_over",
        _ => return None,
    })
}

/// Checks the game folder at `dir`.
pub fn run(dir: &Path) -> Report {
    let mut c = Checker {
        dir,
        report: Report::default(),
        config: GameConfig::default(),
        program: Program::default(),
        rooms: BTreeMap::new(),
        characters: BTreeSet::new(),
        locales: Vec::new(),
        tables: HashMap::new(),
        checked_encounters: BTreeSet::new(),
    };
    c.config();
    c.lang_tables();
    c.characters();
    c.battle_data();
    c.scripts();
    c.rooms();
    c.config_references();
    c.statements();
    c.ambient();
    c.line_ids();
    c.report
        .issues
        .sort_by(|a, b| (a.severity, &a.at).cmp(&(b.severity, &b.at)));
    c.report
}

struct Checker<'a> {
    dir: &'a Path,
    report: Report,
    config: GameConfig,
    program: Program,
    /// Rooms that loaded, by id.
    rooms: BTreeMap<String, Room>,
    /// Ids with a `data/characters/<id>.ron`.
    characters: BTreeSet<String>,
    /// Every language of the game, source first.
    locales: Vec<String>,
    /// Merged translation table per locale.
    tables: HashMap<String, HashMap<String, String>>,
    checked_encounters: BTreeSet<String>,
}

impl Checker<'_> {
    fn issue(&mut self, severity: Severity, at: impl Into<String>, message: impl Into<String>) {
        self.report.issues.push(Issue {
            severity,
            at: at.into(),
            message: message.into(),
        });
    }

    fn error(&mut self, at: impl Into<String>, message: impl Into<String>) {
        self.issue(Severity::Error, at, message);
    }

    fn warn(&mut self, at: impl Into<String>, message: impl Into<String>) {
        self.issue(Severity::Warning, at, message);
    }

    /// `path` relative to the game folder, for messages.
    fn rel(&self, path: &Path) -> String {
        path.strip_prefix(self.dir)
            .unwrap_or(path)
            .display()
            .to_string()
    }

    fn files_in(&mut self, folder: &str, ext: &str) -> Vec<PathBuf> {
        let out: Vec<PathBuf> = vfs::list(&self.dir.join(folder))
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == ext))
            .collect();
        self.report.files += out.len();
        out
    }

    /// Whether some language version of an image or file exists.
    fn asset_exists(&self, path: &Path) -> bool {
        let locales: Vec<&str> = self.locales.iter().map(String::as_str).collect();
        localized_candidates(path, &locales)
            .iter()
            .any(|p| vfs::is_file(p))
    }

    fn audio_exists(&self, kind: &str, id: &str) -> bool {
        ["ogg", "wav"].iter().any(|ext| {
            self.asset_exists(
                &self
                    .dir
                    .join("assets/audio")
                    .join(kind)
                    .join(format!("{id}.{ext}")),
            )
        })
    }

    fn need_audio(&mut self, at: &str, kind: &str, id: &str) {
        if !id.is_empty() && !self.audio_exists(kind, id) {
            self.warn(
                at,
                format!("ses dosyası yok / sound file missing: assets/audio/{kind}/{id}.ogg|wav"),
            );
        }
    }

    /// Warns when an image under `assets/` is missing.
    fn need_image(&mut self, at: &str, rel: &str) {
        if !self.asset_exists(&self.dir.join("assets").join(rel)) {
            self.warn(at, format!("görsel yok / image missing: assets/{rel}"));
        }
    }

    // ---- Files that must parse ----

    fn config(&mut self) {
        self.report.files += 1;
        match GameConfig::load(self.dir) {
            Ok(c) => self.config = c,
            Err(e) => self.error("", e.to_string()),
        }
        self.locales = available_locales(self.dir, &self.config);
    }

    fn lang_tables(&mut self) {
        for locale in self.locales.clone() {
            let mut table = HashMap::new();
            for path in self.files_in(&format!("lang/{locale}"), "ron") {
                let parsed = vfs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|src| parse_table(&src, &path).map_err(|e| e.to_string()));
                match parsed {
                    Ok(entries) => {
                        for (k, v) in entries {
                            if !v.is_empty() {
                                table.entry(k).or_insert(v);
                            }
                        }
                    }
                    Err(e) => self.error("", e),
                }
            }
            self.tables.insert(locale, table);
        }
    }

    fn characters(&mut self) {
        for path in self.files_in("data/characters", "ron") {
            let Some(id) = stem(&path) else { continue };
            self.characters.insert(id.clone());
            let def = match CharacterDef::load(self.dir, &id) {
                Ok(d) => d,
                Err(e) => {
                    self.error("", e.to_string());
                    continue;
                }
            };
            // Every outfit the scripts may switch to is checked in
            // `statements`; here only the starting one.
            self.need_sprite(&self.rel(&path), &def.sprite_name(&def.outfit));
        }
    }

    /// A `<name>.sprite.png` with a `.sprite.ron` that parses.
    fn need_sprite(&mut self, at: &str, name: &str) {
        let (png, ron) = sprite_paths(&self.dir.join("assets/sprites"), name);
        if !self.asset_exists(&png) {
            self.warn(
                at,
                format!(
                    "sprite görseli yok / sprite image missing: {}",
                    self.rel(&png)
                ),
            );
        }
        if vfs::is_file(&ron) {
            if let Err(e) = SpriteSheet::load(&ron) {
                self.error("", e.to_string());
            }
        } else {
            self.warn(
                at,
                format!(
                    "sprite tanımı yok / sprite file missing: {}",
                    self.rel(&ron)
                ),
            );
        }
    }

    fn battle_data(&mut self) {
        for path in self.files_in("data/enemies", "ron") {
            let at = self.rel(&path);
            let Some(id) = stem(&path) else { continue };
            match EnemyDef::load(self.dir, &id) {
                Ok(def) => {
                    if !def.sprite.is_empty() {
                        self.need_image(&at, &format!("battle/{}.png", def.sprite));
                    }
                    for p in &def.patterns {
                        if !vfs::is_file(&self.dir.join(format!("data/patterns/{p}.ron"))) {
                            self.error(&at, format!("desen yok / unknown pattern '{p}'"));
                        }
                    }
                }
                Err(e) => self.error("", e.to_string()),
            }
        }
        for path in self.files_in("data/patterns", "ron") {
            let at = self.rel(&path);
            let Some(id) = stem(&path) else { continue };
            match PatternDef::load(self.dir, &id) {
                Ok(Some(def)) => {
                    let bullets: BTreeSet<String> =
                        def.emitters.iter().map(|e| e.bullet.clone()).collect();
                    for b in bullets.iter().filter(|b| !b.is_empty()) {
                        self.need_image(&at, &format!("battle/bullets/{b}.png"));
                    }
                }
                Ok(None) => {}
                Err(e) => self.error("", e.to_string()),
            }
        }
        for path in self.files_in("data/encounters", "ron") {
            if let Some(id) = stem(&path) {
                self.encounter(&self.rel(&path), &id);
            }
        }
    }

    /// An encounter exists, its enemies have files, its images and music
    /// exist. Each id is checked once.
    fn encounter(&mut self, at: &str, id: &str) {
        if !self.checked_encounters.insert(id.to_string()) {
            return;
        }
        match EncounterDef::load(self.dir, id) {
            Ok(Some(enc)) => {
                for e in &enc.enemies {
                    if !vfs::is_file(&self.dir.join(format!("data/enemies/{e}.ron"))) {
                        self.error(at, format!("düşman yok / unknown enemy '{e}' (encounter '{id}')"));
                    }
                }
                if !enc.background.is_empty() {
                    self.need_image(at, &format!("battle/bg/{}.png", enc.background));
                }
                self.need_audio(at, "music", &enc.music);
            }
            Ok(None) => self.error(
                at,
                format!(
                    "savaş yok / unknown encounter '{id}': data/encounters/{id}.ron veya / or data/enemies/{id}.ron"
                ),
            ),
            Err(e) => self.error("", e.to_string()),
        }
    }

    fn scripts(&mut self) {
        let mut paths = Vec::new();
        collect_story_files(&self.dir.join("story"), &mut paths);
        paths.sort();
        self.report.files += paths.len();
        for path in paths {
            let name = self.rel(&path);
            let src = match vfs::read_to_string(&path) {
                Ok(s) => s,
                Err(e) => {
                    self.error(&name, format!("okunamadı / could not read: {e}"));
                    continue;
                }
            };
            if let Err(e) = story::parse_file(&mut self.program, &name, &src) {
                self.error("", e.to_string());
            }
        }
        for e in story::parser::validate(&self.program) {
            self.error("", e.to_string());
        }
    }

    fn rooms(&mut self) {
        for path in self.files_in("rooms", "tmj") {
            let Some(id) = stem(&path) else { continue };
            match tiled::load_room(self.dir, &id) {
                Ok(room) => {
                    if room.tile_size != self.config.tile_size {
                        self.error(
                            self.rel(&path),
                            format!(
                                "tile boyu {}, game.ron'da {} / tile size differs from game.ron",
                                room.tile_size, self.config.tile_size
                            ),
                        );
                    }
                    self.rooms.insert(id, room);
                }
                Err(e) => self.error("", e.to_string()),
            }
        }
        let rooms: Vec<Room> = self.rooms.values().cloned().collect();
        for room in &rooms {
            self.room_references(room);
        }
    }

    fn room_references(&mut self, room: &Room) {
        let at = format!("rooms/{}.tmj", room.id);
        for ts in &room.tilesets {
            if !vfs::is_file(&ts.image) {
                self.error(
                    &at,
                    format!(
                        "tileset görseli yok / tileset image missing: {}",
                        self.rel(&ts.image)
                    ),
                );
            }
        }
        for prop in ["on_load", "ambient"] {
            if let Some(label) = room.properties_str(prop) {
                self.need_label(&at, &format!("'{prop}'"), &label);
            }
        }
        if let Some(music) = room.properties_str("music") {
            self.need_audio(&at, "music", &music);
        }
        for o in &room.objects {
            let at = format!("{at}: {}", o.id);
            for prop in ["on_interact", "on_touch", "on_enter", "ambient"] {
                if let Some(label) = o.prop(prop) {
                    self.need_label(&at, &format!("'{prop}'"), label);
                }
            }
            if let Some(cond) = o.prop("condition") {
                if let Err(e) = story::parse_expr(&at, cond) {
                    self.error("", e.to_string());
                }
            }
            if let Some(sprite) = o.prop("sprite") {
                self.need_sprite(&at, sprite);
            }
            if o.kind == ObjectKind::Door {
                match o.door_target() {
                    Some(t) => self.need_spawn(&at, &t.room, &t.spawn),
                    None => self.error(
                        &at,
                        "kapının target_room/target_spawn'ı eksik / door without target_room/target_spawn",
                    ),
                }
            }
        }
    }

    fn need_label(&mut self, at: &str, what: &str, label: &str) {
        if !self.program.labels.contains_key(label) {
            self.error(
                at,
                format!("{what}: tanımsız label '{label}' / unknown label"),
            );
        }
    }

    fn need_spawn(&mut self, at: &str, room: &str, spawn: &str) {
        match self.rooms.get(room) {
            None => self.error(at, format!("oda yok / unknown room '{room}'")),
            Some(r) => match r.spawn(spawn) {
                None => self.error(
                    at,
                    format!("'{room}' odasında '{spawn}' spawn'ı yok / no such spawn in that room"),
                ),
                Some(((x, y), _)) if r.is_blocked(x, y) => self.error(
                    at,
                    format!("'{room}/{spawn}' kapalı bir karede / spawn is on a blocked tile"),
                ),
                Some(_) => {}
            },
        }
    }

    fn need_character(&mut self, at: &str, id: &str) {
        if !self.characters.contains(id) {
            self.error(
                at,
                format!("karakter yok / unknown character '{id}' (data/characters/{id}.ron)"),
            );
        }
    }

    fn config_references(&mut self) {
        let at = "game.ron";
        let c = self.config.clone();
        self.need_spawn(at, &c.start_room, &c.start_spawn);
        for id in &c.party {
            self.need_character(at, id);
        }
        if !c.font.is_empty() && !vfs::is_file(&self.dir.join("assets/fonts").join(&c.font)) {
            self.warn(
                at,
                format!("font yok / font missing: assets/fonts/{}", c.font),
            );
        }
        if !c.soul_sprite.is_empty() {
            self.need_image(at, &format!("battle/{}.png", c.soul_sprite));
        }
        let b = &c.battle;
        for id in [
            &c.game_over_sfx,
            &b.hit_sfx,
            &b.graze_sfx,
            &b.foe_hit_sfx,
            &b.foe_down_sfx,
            &b.win_sfx,
            &b.lose_sfx,
        ] {
            self.need_audio(at, "sfx", id);
        }
    }

    // ---- Script statements ----

    fn statements(&mut self) {
        let source = self.config.source_lang.clone();
        let blocks = self.program.blocks.clone();
        for stmt in blocks.iter().flatten() {
            let at = self.program.locate(stmt.pos);
            match &stmt.kind {
                StmtKind::Teleport { room, spawn } => self.need_spawn(&at, room, spawn),
                StmtKind::Join(who) | StmtKind::Leave(who) | StmtKind::Leader(who) => {
                    self.need_character(&at, who)
                }
                StmtKind::Heal(who) if who != "party" => self.need_character(&at, who),
                StmtKind::GiveExp { who: Some(who), .. } => self.need_character(&at, who),
                StmtKind::Outfit { who, outfit } => {
                    self.need_character(&at, who);
                    if let Ok(def) = CharacterDef::load(self.dir, who) {
                        self.need_sprite(&at, &def.sprite_name(outfit));
                    }
                }
                StmtKind::Say { speaker, .. } => {
                    let known = matches!(speaker.as_str(), "narrator" | "sign")
                        || self.characters.contains(speaker)
                        || self.has_key(&source, &format!("char_{speaker}"));
                    if !known {
                        self.warn(
                            &at,
                            format!(
                                "'{speaker}' ne karakter ne de char_{speaker} çevirisi var (yazım hatası?) / \
                                 neither a character nor a char_{speaker} text (typo?)"
                            ),
                        );
                    }
                }
                StmtKind::Show { emotion, .. } | StmtKind::Emotion { emotion, .. } => {
                    let e = &self.config.emotions;
                    let unknown = !emotion.is_empty() && !e.is_empty() && !e.contains(emotion);
                    if unknown {
                        self.warn(
                            &at,
                            format!("'{emotion}' game.ron emotions listesinde yok / not in game.ron emotions"),
                        );
                    }
                }
                StmtKind::GiveItem { id, .. } | StmtKind::TakeItem { id, .. } => {
                    if !self.has_key(&source, &format!("item_{id}")) {
                        self.warn(
                            &at,
                            format!("eşyanın adı yok / item has no name: 'item_{id}' ({source})"),
                        );
                    }
                }
                StmtKind::GiveMoney { unit: Some(u), .. }
                | StmtKind::TakeMoney { unit: Some(u), .. } => {
                    if !self.config.currency.iter().any(|c| &c.id == u) {
                        self.error(
                            &at,
                            format!("'{u}' game.ron'daki para birimlerinden biri değil / not a currency in game.ron"),
                        );
                    }
                }
                StmtKind::Music(id) => self.need_audio(&at, "music", id),
                StmtKind::Sfx(id) => self.need_audio(&at, "sfx", id),
                StmtKind::Bg(name) => self.need_image(&at, &format!("backgrounds/{name}.png")),
                StmtKind::Battle {
                    encounter, music, ..
                } => {
                    self.encounter(&at, encounter);
                    if let Some(m) = music {
                        self.need_audio(&at, "music", m);
                    }
                }
                _ => {}
            }
        }
        // Full-body images are needed only where a full-body is shown:
        // inside `novel:` (unless `portrait` is asked for) or with
        // `show x fullbody`.
        let in_novel: BTreeSet<BlockId> = blocks
            .iter()
            .flatten()
            .filter_map(|s| match s.kind {
                StmtKind::Novel(b) => Some(b),
                _ => None,
            })
            .flat_map(|b| self.nested_blocks(b))
            .collect();
        let mut fullbody = Vec::new();
        for (i, block) in blocks.iter().enumerate() {
            for stmt in block {
                if let StmtKind::Show { who, kind, .. } = &stmt.kind {
                    let shown = match kind {
                        ShowKind::Fullbody => true,
                        ShowKind::Auto => in_novel.contains(&i),
                        ShowKind::Portrait => false,
                    };
                    if shown {
                        fullbody.push((self.program.locate(stmt.pos), who.clone()));
                    }
                }
            }
        }
        for (at, who) in fullbody {
            self.need_image(&at, &format!("fullbody/{who}/neutral.png"));
        }
    }

    fn has_key(&self, locale: &str, key: &str) -> bool {
        self.tables.get(locale).is_some_and(|t| t.contains_key(key))
    }

    /// `root` and every block written inside it (if/menu/novel/battle
    /// branches), without following jumps.
    fn nested_blocks(&self, root: BlockId) -> Vec<BlockId> {
        let mut out = vec![root];
        let mut i = 0;
        while i < out.len() {
            for stmt in &self.program.blocks[out[i]] {
                out.extend(child_blocks(&stmt.kind));
            }
            i += 1;
        }
        out
    }

    /// Ambient scripts may not use commands that make the player wait.
    /// Follows jumps and calls; each label is reported once.
    fn ambient(&mut self) {
        let mut roots: Vec<(String, String)> = Vec::new();
        for room in self.rooms.values() {
            let at = format!("rooms/{}.tmj", room.id);
            if let Some(l) = room.properties_str("ambient") {
                roots.push((at.clone(), l));
            }
            for o in &room.objects {
                if let Some(l) = o.prop("ambient") {
                    roots.push((format!("{at}: {}", o.id), l.to_string()));
                }
            }
        }
        for stmt in self.program.blocks.iter().flatten() {
            if let StmtKind::Ambient { start: true, label } = &stmt.kind {
                roots.push((self.program.locate(stmt.pos), label.clone()));
            }
        }

        let mut seen_labels = BTreeSet::new();
        let mut reported: BTreeSet<(usize, usize, usize)> = BTreeSet::new();
        for (started_at, label) in roots {
            let mut queue = vec![label];
            while let Some(label) = queue.pop() {
                if !seen_labels.insert(label.clone()) {
                    continue;
                }
                let Some(l) = self.program.labels.get(&label) else {
                    continue; // already reported as an unknown label
                };
                for b in self.nested_blocks(l.block) {
                    for stmt in &self.program.blocks[b] {
                        match &stmt.kind {
                            StmtKind::Jump(t) | StmtKind::Call(t) => queue.push(t.clone()),
                            kind => {
                                let Some(what) = ambient_forbidden(kind) else {
                                    continue;
                                };
                                let Pos { file, line, col } = stmt.pos;
                                if reported.insert((file, line, col)) {
                                    self.report.issues.push(Issue {
                                        severity: Severity::Error,
                                        at: self.program.locate(stmt.pos),
                                        message: format!(
                                            "'{what}' ambiyans kanalında kullanılamaz (oyuncuyu bekletir; {started_at} ambiyans olarak başlatıyor) / \
                                             not allowed on the ambient channel"
                                        ),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // ---- #line ids and translations ----

    fn line_ids(&mut self) {
        // (id or None, position) of every dialogue line and choice.
        let mut lines: Vec<(Option<String>, Pos)> = Vec::new();
        for stmt in self.program.blocks.iter().flatten() {
            match &stmt.kind {
                StmtKind::Say { line_id, .. } => lines.push((line_id.clone(), stmt.pos)),
                StmtKind::Menu(choices) => {
                    lines.extend(choices.iter().map(|c| (c.line_id.clone(), c.pos)))
                }
                _ => {}
            }
        }
        lines.sort_by_key(|(_, p)| (p.file, p.line, p.col));

        let mut first: HashMap<String, Pos> = HashMap::new();
        let targets: Vec<String> = self.locales.iter().skip(1).cloned().collect();
        for (id, pos) in lines {
            let at = self.program.locate(pos);
            let Some(id) = id else {
                if !targets.is_empty() {
                    self.warn(
                        &at,
                        "#line id yok, çevrilemez; `deltaslop lang-extract` çalıştırın / \
                         no #line id, cannot be translated; run lang-extract",
                    );
                }
                continue;
            };
            if let Some(prev) = first.get(&id) {
                let prev = self.program.locate(*prev);
                self.error(
                    &at,
                    format!("#line {id} zaten {prev} içinde kullanılmış / duplicate #line id"),
                );
                continue;
            }
            first.insert(id.clone(), pos);
            for locale in &targets {
                if !self.has_key(locale, &id) {
                    self.warn(
                        &at,
                        format!("{locale}: çeviri yok / missing translation (#line {id})"),
                    );
                }
            }
        }

        // UI and name keys: what the source language names, every other
        // language should too.
        let source = self.config.source_lang.clone();
        let Some(src_table) = self.tables.get(&source) else {
            return;
        };
        let mut src_keys: Vec<&String> = src_table
            .keys()
            .filter(|k| !first.contains_key(*k))
            .collect();
        src_keys.sort();
        let mut out = Vec::new();
        for locale in &targets {
            for key in &src_keys {
                if !self.has_key(locale, key) {
                    out.push((
                        format!("lang/{locale}"),
                        format!("çeviri yok / missing translation: '{key}'"),
                    ));
                }
            }
        }
        for (at, m) in out {
            self.warn(at, m);
        }
    }
}

fn stem(path: &Path) -> Option<String> {
    path.file_stem()?.to_str().map(String::from)
}

/// Blocks written directly inside a statement.
fn child_blocks(kind: &StmtKind) -> Vec<BlockId> {
    match kind {
        StmtKind::If {
            branches,
            else_block,
        } => branches
            .iter()
            .map(|(_, b)| *b)
            .chain(*else_block)
            .collect(),
        StmtKind::Menu(choices) => choices.iter().map(|c| c.block).collect(),
        StmtKind::Novel(b) => vec![*b],
        StmtKind::Battle {
            on_win, on_lose, ..
        } => on_win.iter().chain(on_lose).copied().collect(),
        _ => Vec::new(),
    }
}

/// Every `.story` file under `dir`, any depth.
pub fn collect_story_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for path in vfs::list(dir) {
        if vfs::is_dir(&path) {
            collect_story_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "story") {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../games/demo")
    }

    /// A scratch copy of the demo the test can break.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("deltaslop-check-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        copy_dir(&demo_dir(), &dir);
        dir
    }

    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap();
            if p.is_dir() {
                if name != "build" {
                    copy_dir(&p, &to.join(name));
                }
            } else {
                std::fs::copy(&p, to.join(name)).unwrap();
            }
        }
    }

    fn errors(r: &Report) -> Vec<String> {
        r.issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .map(|i| i.to_string())
            .collect()
    }

    #[test]
    fn demo_is_clean() {
        let r = run(&demo_dir());
        let all: Vec<String> = r.issues.iter().map(|i| i.to_string()).collect();
        assert!(r.issues.is_empty(), "{all:#?}");
        assert!(r.files >= 15, "{}", r.files);
    }

    #[test]
    fn broken_script_reports_line_number() {
        let dir = scratch("broken");
        let path = dir.join("story/ev.story");
        let mut src = std::fs::read_to_string(&path).unwrap();
        // A jump to nowhere, a teleport to a missing room, a duplicate id,
        // a say in an ambient label and a syntax error in another file.
        src.push_str(
            "\nlabel check_test:\n    jump yok_boyle\n    teleport mars giris\n    give money 5 kurus\n\
             \nlabel check_ambient:\n    ada \"merhaba\" #line:dup1\n    ada \"tekrar\" #line:dup1\n\
             \nlabel check_start:\n    ambient start check_ambient\n",
        );
        std::fs::write(&path, src.clone()).unwrap();
        std::fs::write(dir.join("story/bozuk.story"), "label x:\n    set = 3\n").unwrap();
        let line_of = |needle: &str| src.lines().position(|l| l.contains(needle)).unwrap() + 1;

        let r = run(&dir);
        let errs = errors(&r);
        let has = |what: String| {
            assert!(
                errs.iter().any(|e| e.contains(&what)),
                "no '{what}' in {errs:#?}"
            )
        };
        has(format!(
            "story/ev.story:{}:5: tanımsız label 'yok_boyle'",
            line_of("jump yok_boyle")
        ));
        has(format!(
            "story/ev.story:{}:5: oda yok",
            line_of("teleport mars")
        ));
        has(format!("story/ev.story:{}:5: 'kurus'", line_of("kurus")));
        has(format!(
            "story/ev.story:{}:5: #line dup1 zaten",
            line_of("\"tekrar\"")
        ));
        has(format!(
            "story/ev.story:{}:5: 'konuşma / say' ambiyans",
            line_of("\"merhaba\"")
        ));
        has("story/bozuk.story:2:".to_string());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_room_and_translation() {
        let dir = scratch("rooms");
        std::fs::remove_file(dir.join("rooms/ev.tmj")).unwrap();
        // Drop one translated line.
        let en = dir.join("lang/en-us");
        for p in std::fs::read_dir(&en).unwrap() {
            let p = p.unwrap().path();
            let src = std::fs::read_to_string(&p).unwrap();
            let mut table: BTreeMap<String, String> = ron::from_str(&src).unwrap();
            if let Some(k) = table.keys().find(|k| k.starts_with("bahce")).cloned() {
                table.remove(&k);
                std::fs::write(&p, ron::to_string(&table).unwrap()).unwrap();
                break;
            }
        }
        let r = run(&dir);
        assert!(
            errors(&r)
                .iter()
                .any(|e| e.contains("oda yok / unknown room 'ev'")),
            "{:#?}",
            r.issues
        );
        assert!(r
            .issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains("en-us: çeviri yok")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
