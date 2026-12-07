//! `Explore` mode: walking around a room on the grid, NPCs, triggers and
//! scripted movement.
//!
//! Explore does not run scripts itself. It reports what happened
//! ([`WorldEvent`]) and carries out world commands (`teleport`, `move`,
//! `face`) for the game loop, which owns the interpreter.

pub mod camera;
mod draw;
pub mod movement;
pub mod party;
pub mod script_walk;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use data::room::DoorTarget;
use data::{CharacterDef, Dir, GameConfig, GameState, ObjectKind, Room, RoomObject};
use macroquad::prelude::*;
use story::ast::{Expr, MoveTarget};
use story::eval::{eval, Scope};
use story::{ObjectRef, ThreadId};

use crate::assets::TextureCache;
use crate::input::{Action, InputState};
use crate::sprites::SpriteCache;
use movement::{DirInput, Mover, StepTiming};
use party::{AnimClock, PartyMovers};

/// Length of the fade out and of the fade in when going through a door.
const FADE_TIME: f32 = 0.15;
/// Size, in tiles, of the empty room shown when a room fails to load.
const FALLBACK_ROOM_SIZE: (u32, u32) = (20, 15);

/// Something the game loop must react to.
#[derive(Debug, Clone, PartialEq)]
pub enum WorldEvent {
    /// Run a label on the main channel (interaction, trigger, `on_load`).
    RunMain {
        label: String,
        object: Option<ObjectRef>,
    },
    /// A new room is shown: stop old ambient scripts, start these.
    RoomEntered {
        /// Id of the room, for `on room_enter <room>:` hooks.
        room: String,
        on_load: Option<String>,
        /// The room's `music` property (`none` = silence; missing = keep
        /// what plays).
        music: Option<String>,
        ambient: Vec<(String, Option<ObjectRef>)>,
    },
    /// A scripted `move` finished.
    MoveDone(ThreadId),
    /// The player used a `save_point` object that has no `on_interact`:
    /// open the save menu.
    SavePoint,
}

/// Where the party appears when the world is created.
#[derive(Debug, Clone, PartialEq)]
pub enum StartAt {
    /// On a `spawn` object (new game).
    Spawn(String),
    /// On a tile, looking in a direction (loaded save).
    Tile((i32, i32), Dir),
}

/// A party member on the map. `Explore::members[i]` stands in
/// `Explore::movers.slots[i]`; index 0 is the leader.
struct Member {
    id: String,
    sprite: String,
    anim: AnimClock,
}

/// A room object with a `sprite` property: drawn, and can be moved by scripts.
struct Npc {
    mover: Mover,
    anim: AnimClock,
    sprite: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Actor {
    Slot(usize),
    Npc(String),
}

struct ScriptWalk {
    thread: ThreadId,
    actor: Actor,
    steps: VecDeque<Dir>,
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
    defs: HashMap<String, CharacterDef>,
    members: Vec<Member>,
    movers: PartyMovers,
    npcs: HashMap<String, Npc>,
    /// Parsed `condition` properties, by object id.
    conditions: HashMap<String, Expr>,
    /// Objects whose condition is false this frame.
    hidden: HashSet<String>,
    /// Conditions that failed to evaluate; warned once.
    broken_conditions: HashSet<String>,
    walks: Vec<ScriptWalk>,
    transition: Option<Transition>,
    /// Object whose `on_touch` already fired for the current bump.
    touched: Option<String>,
    events: Vec<WorldEvent>,
}

impl Explore {
    /// Opens `state.current_room` and places the party at `start`.
    pub fn new(
        game_dir: &Path,
        config: &GameConfig,
        state: &mut GameState,
        start: StartAt,
        locales: Vec<String>,
    ) -> Self {
        let room =
            load_room(game_dir, &state.current_room, config.tile_size).unwrap_or_else(|| {
                Room::empty(
                    &state.current_room,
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
            defs: HashMap::new(),
            members: Vec::new(),
            movers: PartyMovers::new(1, (0, 0), Dir::Down),
            npcs: HashMap::new(),
            conditions: HashMap::new(),
            hidden: HashSet::new(),
            broken_conditions: HashSet::new(),
            walks: Vec::new(),
            transition: None,
            touched: None,
            events: Vec::new(),
        };
        explore.textures.set_locales(locales);
        explore.sync_party(state);
        explore.enter_room(room, start);
        explore.write_position(state);
        explore
    }

    /// Copies the room and the leader's tile and facing into the state, so
    /// a save made now puts the party back here.
    pub fn write_position(&self, state: &mut GameState) {
        let leader = self.movers.leader();
        state.current_room = self.room.id.clone();
        state.player_tile = leader.tile;
        state.facing = leader.facing;
    }

    /// Language changed: reload images that have per-language versions.
    pub fn set_locales(&mut self, locales: Vec<String>) {
        self.textures.set_locales(locales);
        self.sprites.clear();
        self.tileset_textures = self
            .room
            .tilesets
            .iter()
            .map(|ts| self.textures.get(&ts.image))
            .collect();
        let names: Vec<String> = self
            .members
            .iter()
            .map(|m| m.sprite.clone())
            .chain(self.npcs.values().map(|n| n.sprite.clone()))
            .collect();
        for name in names {
            self.sprites.get(&name, &mut self.textures);
        }
    }

    /// No door fade, no step in progress and no scripted walk: a safe
    /// moment to open the menu.
    pub fn is_idle(&self) -> bool {
        self.transition.is_none() && !self.movers.leader().is_moving() && self.walks.is_empty()
    }

    /// The room's `save_allowed` property (missing = allowed).
    pub fn room_save_allowed(&self) -> bool {
        !matches!(
            self.room.properties.get("save_allowed"),
            Some(data::room::PropValue::Bool(false))
        )
    }

    // ---- Party ----

    fn def(&mut self, id: &str) -> &CharacterDef {
        let game_dir = &self.game_dir;
        // `entry().or_insert_with` loads each character file once.
        self.defs.entry(id.to_string()).or_insert_with(|| {
            CharacterDef::load(game_dir, id).unwrap_or_else(|e| {
                log::error!("{e}");
                CharacterDef::fallback(id)
            })
        })
    }

    /// Makes the shown party match `state.party` (join, leave, leader,
    /// outfit). New characters get their starting outfit from their file.
    fn sync_party(&mut self, state: &mut GameState) {
        for id in state.party.clone() {
            if !state.members.contains_key(&id) {
                // A character without a file (new games create members for
                // every character file): start from the fallback definition.
                let member = data::MemberState::from_def(self.def(&id));
                state.members.insert(id.clone(), member);
            }
        }
        let wanted: Vec<(String, String)> = state
            .party
            .iter()
            .map(|id| {
                let outfit = state
                    .members
                    .get(id)
                    .map(|m| m.outfit.clone())
                    .unwrap_or_default();
                (id.clone(), outfit)
            })
            .collect();
        let same = wanted.len() == self.members.len()
            && wanted.iter().zip(&self.members).all(|((id, outfit), m)| {
                *id == m.id && m.sprite == self.defs[id].sprite_name(outfit)
            });
        if same {
            return;
        }
        let mut old: HashMap<String, AnimClock> =
            self.members.drain(..).map(|m| (m.id, m.anim)).collect();
        for (id, outfit) in wanted {
            let sprite = self.def(&id).sprite_name(&outfit);
            self.sprites.get(&sprite, &mut self.textures);
            self.members.push(Member {
                anim: old.remove(&id).unwrap_or_default(),
                id,
                sprite,
            });
        }
        self.movers.resize(self.members.len());
    }

    // ---- Rooms ----

    /// Switches to `room` and places the party.
    fn enter_room(&mut self, room: Room, start: StartAt) {
        let (tile, facing) = match start {
            StartAt::Tile(tile, facing) => (tile, facing),
            // A missing spawn (or an empty name, `--start-room` without
            // one) falls back to the room's first spawn, then to (0,0).
            StartAt::Spawn(spawn) => match room.spawn(&spawn) {
                Some(found) => found,
                None => match room.first_spawn() {
                    Some((first, tile, facing)) => {
                        if !spawn.is_empty() {
                            log::warn!(
                                "oda '{}': spawn '{spawn}' bulunamadı, ilk spawn '{first}' kullanılıyor / \
                                 spawn not found, using the first spawn",
                                room.id
                            );
                        }
                        (tile, facing)
                    }
                    None => {
                        log::warn!(
                            "oda '{}': hiç spawn yok, (0,0) kullanılıyor / no spawn at all, using (0,0)",
                            room.id
                        );
                        ((0, 0), Dir::Down)
                    }
                },
            },
        };
        self.movers.teleport(tile, facing);
        // Walks of the old room's actors can never finish; release their scripts.
        for w in self.walks.drain(..) {
            self.events.push(WorldEvent::MoveDone(w.thread));
        }
        self.set_room(room);
        let on_load = self.room.properties_str("on_load");
        let music = self.room.properties_str("music");
        let ambient = self.room_ambient();
        self.events.push(WorldEvent::RoomEntered {
            room: self.room.id.clone(),
            on_load,
            music,
            ambient,
        });
    }

    /// Ambient labels of the room and its objects.
    pub fn room_ambient(&self) -> Vec<(String, Option<ObjectRef>)> {
        let mut out = Vec::new();
        if let Some(label) = self.room.properties_str("ambient") {
            out.push((label, None));
        }
        for o in &self.room.objects {
            if let Some(label) = o.prop("ambient") {
                out.push((label.to_string(), Some(self.object_ref(o))));
            }
        }
        out
    }

    fn set_room(&mut self, room: Room) {
        self.tileset_textures = room
            .tilesets
            .iter()
            .map(|ts| self.textures.get(&ts.image))
            .collect();

        self.conditions.clear();
        self.broken_conditions.clear();
        for o in &room.objects {
            if let Some(src) = o.prop("condition") {
                let file = format!("{}/{} condition", room.id, o.id);
                match story::parse_expr(&file, src) {
                    Ok(e) => {
                        self.conditions.insert(o.id.clone(), e);
                    }
                    Err(e) => log::warn!("{e} (koşul yok sayıldı / condition ignored)"),
                }
            }
        }

        self.npcs.clear();
        for o in &room.objects {
            if let Some(sprite) = o.prop("sprite") {
                self.sprites.get(sprite, &mut self.textures);
                self.npcs.insert(
                    o.id.clone(),
                    Npc {
                        mover: Mover::new((o.rect.x, o.rect.y), o.facing()),
                        anim: AnimClock::default(),
                        sprite: sprite.to_string(),
                    },
                );
            }
        }
        self.room = room;
        self.hidden.clear();
        log::info!("oda / room: {}", self.room.id);
    }

    /// `teleport <room> <spawn>`. A room that fails to load is logged and
    /// the party stays where it is.
    pub fn teleport(&mut self, room: &str, spawn: &str) {
        match load_room(&self.game_dir, room, self.expected_tile_size) {
            Some(r) => self.enter_room(r, StartAt::Spawn(spawn.to_string())),
            None => log::warn!("teleport: oda '{room}' yüklenemedi / room could not be loaded"),
        }
    }

    /// F5: reload the room, images and character files from disk, keeping
    /// everyone where they stand.
    pub fn reload(&mut self, state: &mut GameState) {
        self.textures.clear();
        self.sprites.clear();
        self.defs.clear();
        self.members.clear();
        self.sync_party(state);
        let positions: HashMap<String, (Mover, AnimClock)> = self
            .npcs
            .drain()
            .map(|(id, n)| (id, (n.mover, n.anim)))
            .collect();
        let room = load_room(&self.game_dir, &self.room.id, self.expected_tile_size)
            .unwrap_or_else(|| std::mem::replace(&mut self.room, Room::empty("", 1, 1, 32)));
        self.set_room(room);
        for (id, (mover, anim)) in positions {
            if let Some(n) = self.npcs.get_mut(&id) {
                n.mover = mover;
                n.anim = anim;
            }
        }
    }

    fn object_ref(&self, o: &RoomObject) -> ObjectRef {
        ObjectRef {
            room: self.room.id.clone(),
            object: o.id.clone(),
        }
    }

    // ---- Scripted actions ----

    fn actor(&self, who: &str) -> Option<Actor> {
        if let Some(i) = self.members.iter().position(|m| m.id == who) {
            return Some(Actor::Slot(i));
        }
        self.npcs
            .contains_key(who)
            .then(|| Actor::Npc(who.to_string()))
    }

    fn actor_mover(&mut self, actor: &Actor) -> Option<&mut Mover> {
        match actor {
            Actor::Slot(i) => self.movers.slots.get_mut(*i),
            Actor::Npc(id) => self.npcs.get_mut(id).map(|n| &mut n.mover),
        }
    }

    /// `move <who> ...`. Finishes with [`WorldEvent::MoveDone`].
    pub fn script_move(&mut self, thread: ThreadId, who: &str, target: &MoveTarget) {
        let Some(actor) = self.actor(who) else {
            log::warn!("move: '{who}' bu odada yok / not in this room");
            self.events.push(WorldEvent::MoveDone(thread));
            return;
        };
        // A new move replaces an unfinished one for the same actor (e.g. an
        // ambient walk restarted after a conversation); its script is released.
        let events = &mut self.events;
        self.walks.retain(|w| {
            let same = w.actor == actor;
            if same {
                events.push(WorldEvent::MoveDone(w.thread));
            }
            !same
        });
        let from = self.actor_mover(&actor).map_or((0, 0), |m| m.tile);
        self.walks.push(ScriptWalk {
            thread,
            actor,
            steps: script_walk::steps(from, target),
        });
    }

    /// `face <who> <dir>`.
    pub fn face(&mut self, who: &str, dir: Dir) {
        match self.actor(who) {
            Some(actor) => {
                if let Some(m) = self.actor_mover(&actor) {
                    m.facing = dir;
                }
            }
            None => log::warn!("face: '{who}' bu odada yok / not in this room"),
        }
    }

    fn update_walks(&mut self) {
        let walk = self.timing.walk;
        let mut walks = std::mem::take(&mut self.walks);
        walks.retain_mut(|w| {
            let moving = self.actor_mover(&w.actor).is_none_or(|m| m.is_moving());
            if moving {
                return true;
            }
            let Some(dir) = w.steps.pop_front() else {
                self.events.push(WorldEvent::MoveDone(w.thread));
                return false;
            };
            match &w.actor {
                Actor::Slot(0) => self.movers.script_step(dir, walk),
                actor => {
                    if let Some(m) = self.actor_mover(actor) {
                        let (dx, dy) = dir.delta();
                        let to = (m.tile.0 + dx, m.tile.1 + dy);
                        m.follow_to(to, walk, 0.0);
                    }
                }
            }
            true
        });
        // Walks started during this update (none today) would be in self.walks.
        walks.append(&mut self.walks);
        self.walks = walks;
    }

    // ---- Per frame ----

    /// One frame. `control` is false while a script, dialogue or fade has
    /// the player's input. Returns what happened.
    pub fn update(
        &mut self,
        input: &InputState,
        dt: f32,
        control: bool,
        state: &mut GameState,
    ) -> Vec<WorldEvent> {
        self.sync_party(state);
        self.update_conditions(state);

        match &mut self.transition {
            Some(Transition::FadeOut { t, target }) => {
                *t += dt;
                if *t >= FADE_TIME {
                    let target = target.clone();
                    self.teleport(&target.room, &target.spawn);
                    self.transition = Some(Transition::FadeIn { t: 0.0 });
                }
                return std::mem::take(&mut self.events);
            }
            Some(Transition::FadeIn { t }) => {
                *t += dt;
                if *t >= FADE_TIME {
                    self.transition = None;
                }
                return std::mem::take(&mut self.events);
            }
            None => {}
        }

        let dir_in = if control {
            dir_input(input)
        } else {
            DirInput::default()
        };
        let (room, npcs, hidden) = (&self.room, &self.npcs, &self.hidden);
        let blocked = |x, y| is_blocked(room, npcs, hidden, x, y);
        let arrived = self.movers.update(dir_in, &self.timing, dt, &blocked);
        for npc in self.npcs.values_mut() {
            npc.mover.advance(dt);
        }
        self.update_walks();
        self.update_anims(dt);

        if control {
            if let Some(tile) = arrived {
                self.on_arrive(tile);
            }
            self.check_touch(dir_in);
            if input.pressed(Action::Confirm) && !self.movers.leader().is_moving() {
                self.interact();
            }
        }
        std::mem::take(&mut self.events)
    }

    fn update_anims(&mut self, dt: f32) {
        for (member, mover) in self.members.iter_mut().zip(&self.movers.slots) {
            // Play the walk cycle faster when the step is shorter (running).
            let speed = mover
                .step_state()
                .map_or(1.0, |(_, duration)| self.timing.walk / duration);
            member.anim.update(dt, mover.is_walking(), speed);
        }
        for npc in self.npcs.values_mut() {
            npc.anim.update(dt, npc.mover.is_moving(), 1.0);
        }
    }

    fn update_conditions(&mut self, state: &GameState) {
        self.hidden.clear();
        for (id, expr) in &self.conditions {
            let obj = ObjectRef {
                room: self.room.id.clone(),
                object: id.clone(),
            };
            let scope = Scope {
                state,
                object: Some(&obj),
            };
            match eval(expr, &scope) {
                Ok(v) if !v.truthy() => {
                    self.hidden.insert(id.clone());
                }
                Ok(_) => {}
                Err(e) => {
                    if self.broken_conditions.insert(id.clone()) {
                        log::warn!("{}/{} condition: {e}", self.room.id, id);
                    }
                }
            }
        }
    }

    /// Active objects covering a tile (NPCs by where they stand now).
    fn active_objects_at(&self, tx: i32, ty: i32) -> Vec<&RoomObject> {
        self.room
            .objects
            .iter()
            .filter(|o| !self.hidden.contains(&o.id))
            .filter(|o| match self.npcs.get(&o.id) {
                Some(npc) => npc.mover.tile == (tx, ty),
                None => o.rect.contains(tx, ty),
            })
            .collect()
    }

    fn run(&mut self, label: &str, o: &RoomObject) {
        self.events.push(WorldEvent::RunMain {
            label: label.to_string(),
            object: Some(self.object_ref(o)),
        });
    }

    fn on_arrive(&mut self, (x, y): (i32, i32)) {
        let objects: Vec<RoomObject> = self.active_objects_at(x, y).into_iter().cloned().collect();
        if let Some(target) = objects.iter().find_map(|o| o.door_target()) {
            self.transition = Some(Transition::FadeOut { t: 0.0, target });
            return;
        }
        for o in &objects {
            for prop in ["on_enter", "on_touch"] {
                if let Some(label) = o.prop(prop) {
                    self.run(label, o);
                }
            }
        }
    }

    /// Bumping into an `on_touch` object fires it once per bump.
    fn check_touch(&mut self, dir_in: DirInput) {
        let leader = self.movers.leader();
        if leader.is_moving() || dir_in.dir != Some(leader.facing) {
            self.touched = None;
            return;
        }
        let (fx, fy) = leader.facing_tile();
        let hit = self
            .active_objects_at(fx, fy)
            .into_iter()
            .find(|o| o.prop("on_touch").is_some())
            .cloned();
        match hit {
            Some(o) if self.touched.as_deref() != Some(o.id.as_str()) => {
                self.touched = Some(o.id.clone());
                if let Some(label) = o.prop("on_touch") {
                    self.run(label, &o);
                }
            }
            Some(_) => {}
            None => self.touched = None,
        }
    }

    /// Z: talk to / use what the leader faces. `interact_through` objects
    /// (counters) let the check reach one tile further.
    fn interact(&mut self) {
        let leader = self.movers.leader();
        let facing = leader.facing;
        let (dx, dy) = facing.delta();
        let (fx, fy) = leader.facing_tile();
        let mut target = self.find_interactable(fx, fy);
        if target.is_none()
            && self
                .active_objects_at(fx, fy)
                .iter()
                .any(|o| data::room::prop_bool(&o.properties, "interact_through"))
        {
            target = self.find_interactable(fx + dx, fy + dy);
        }
        let Some(o) = target else {
            return;
        };
        // A save point without its own script opens the save menu directly.
        if o.kind == ObjectKind::SavePoint && o.prop("on_interact").is_none() {
            self.events.push(WorldEvent::SavePoint);
            return;
        }
        if let Some(npc) = self.npcs.get_mut(&o.id) {
            if !npc.mover.is_moving() {
                npc.mover.facing = script_walk::opposite(facing);
            }
        }
        if let Some(label) = o.prop("on_interact") {
            self.run(label, &o);
        }
    }

    fn find_interactable(&self, x: i32, y: i32) -> Option<RoomObject> {
        self.active_objects_at(x, y)
            .into_iter()
            .find(|o| o.prop("on_interact").is_some() || o.kind == ObjectKind::SavePoint)
            .cloned()
    }

    /// Lines for the F1 overlay.
    pub fn debug_lines(&self) -> Vec<String> {
        let leader = self.movers.leader();
        let (fx, fy) = leader.facing_tile();
        let facing_obj: Vec<&str> = self
            .active_objects_at(fx, fy)
            .iter()
            .map(|o| o.id.as_str())
            .collect();
        let party: Vec<&str> = self.members.iter().map(|m| m.id.as_str()).collect();
        vec![
            format!("room {}", self.room.id),
            format!("party {} (F2: leader)", party.join(" > ")),
            format!(
                "tile {:?} facing {:?} -> {}",
                leader.tile,
                leader.facing,
                if facing_obj.is_empty() {
                    "-".to_string()
                } else {
                    facing_obj.join(", ")
                }
            ),
        ]
    }
}

/// Tile collision + solid objects + NPCs (where they stand and where they
/// are going). Hidden objects (condition false) never block.
fn is_blocked(
    room: &Room,
    npcs: &HashMap<String, Npc>,
    hidden: &HashSet<String>,
    x: i32,
    y: i32,
) -> bool {
    if room.is_tile_blocked(x, y) {
        return true;
    }
    room.objects.iter().any(|o| {
        if hidden.contains(&o.id) {
            return false;
        }
        match npcs.get(&o.id) {
            Some(npc) => {
                (o.kind == ObjectKind::Npc || o.is_solid())
                    && (npc.mover.tile == (x, y) || npc.mover.step_from() == Some((x, y)))
            }
            None => o.is_solid() && o.rect.contains(x, y),
        }
    })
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
    fn newest_direction_wins() {
        let mut input = InputState::default();
        input.update(0.1, |a| a == Action::Right);
        input.update(0.1, |a| a == Action::Right || a == Action::Up);
        let d = dir_input(&input);
        assert_eq!(d.dir, Some(Dir::Up));
        assert_eq!(d.held_for, 0.0);
    }

    #[test]
    fn hidden_and_npc_blocking() {
        use data::room::{PropValue, TileRect};
        let mut room = Room::empty("r", 5, 5, 32);
        let obj = |id: &str, kind, x, solid| RoomObject {
            id: id.into(),
            kind,
            rect: TileRect {
                x,
                y: 0,
                w: 1,
                h: 1,
            },
            properties: [("solid".to_string(), PropValue::Bool(solid))].into(),
        };
        room.objects.push(obj("kutu", ObjectKind::Decor, 1, true));
        room.objects.push(obj("deniz", ObjectKind::Npc, 2, false));
        let mut npcs = HashMap::new();
        npcs.insert(
            "deniz".to_string(),
            Npc {
                mover: Mover::new((3, 0), Dir::Down),
                anim: AnimClock::default(),
                sprite: String::new(),
            },
        );
        let mut hidden = HashSet::new();
        assert!(is_blocked(&room, &npcs, &hidden, 1, 0));
        // The NPC blocks where it stands now, not where it was placed.
        assert!(!is_blocked(&room, &npcs, &hidden, 2, 0));
        assert!(is_blocked(&room, &npcs, &hidden, 3, 0));
        hidden.insert("kutu".to_string());
        assert!(!is_blocked(&room, &npcs, &hidden, 1, 0));
    }
}
