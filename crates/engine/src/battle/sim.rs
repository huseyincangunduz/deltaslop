//! The battle's rules (COMBAT.md), without drawing or input devices: the
//! scene feeds it [`Controls`] each frame. Pure logic, so it is unit-tested.

use std::collections::HashMap;

use data::battle::damage;
use data::{
    Aim, AutoShotDef, BattleSettings, EmitFrom, Emitter, EnemyDef, PatternDef, ShotDef,
    SoulBehavior,
};
use macroquad::math::{vec2, Rect, Vec2};

use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};

/// The box the soul moves in.
pub const ARENA: Rect = Rect {
    x: 160.0,
    y: 196.0,
    w: 320.0,
    h: 150.0,
};
/// Top of the party panel at the bottom of the screen.
pub const PANEL_Y: f32 = 380.0;
/// Vertical centre of the enemies.
const FOE_Y: f32 = 104.0;
/// Enemy size before the scene knows its image.
const FOE_SIZE: Vec2 = Vec2::new(64.0, 64.0);

/// Radius of the party's shots.
pub const SHOT_RADIUS: f32 = 3.0;

/// What the player does this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Controls {
    /// Movement direction; any length.
    pub dir: Vec2,
    /// Z held.
    pub fire: bool,
    /// -1 / +1: switch to the previous / next member.
    pub switch: i32,
}

#[derive(Debug, Clone)]
pub struct Fighter {
    pub id: String,
    pub name: String,
    pub hp: i32,
    pub max_hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub shot: ShotDef,
    /// Shots on their own while someone else is controlled.
    pub auto_shot: AutoShotDef,
    pub tint: (u8, u8, u8),
    /// Total damage taken in this battle, for the EXP split.
    pub damage_taken: u64,
    reload: f32,
    auto: f32,
}

impl Fighter {
    // Clippy warns above 7 arguments; a struct for one constructor call
    // site would only move the same list elsewhere, so the lint is allowed.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: &str,
        name: String,
        hp: i32,
        max_hp: i32,
        attack: i32,
        defense: i32,
        shot: ShotDef,
        tint: Option<(u8, u8, u8)>,
    ) -> Self {
        Self {
            id: id.to_string(),
            name,
            hp,
            max_hp,
            attack,
            defense,
            shot,
            auto_shot: AutoShotDef::default(),
            tint: tint.unwrap_or((255, 255, 255)),
            damage_taken: 0,
            reload: 0.0,
            auto: 0.0,
        }
    }

    pub fn is_down(&self) -> bool {
        self.hp < 1
    }
}

#[derive(Debug, Clone)]
pub struct Foe {
    pub def: EnemyDef,
    pub name: String,
    pub hp: i32,
    /// Centre.
    pub pos: Vec2,
    pub size: Vec2,
    /// Seconds left of the white "hit" flash.
    pub flash: f32,
    /// Its soul in the arena (attack phase only).
    pub soul: Vec2,
    wander_to: Vec2,
    wander_left: f32,
    next_pattern: usize,
}

impl Foe {
    pub fn is_down(&self) -> bool {
        self.hp < 1
    }

    pub fn rect(&self) -> Rect {
        Rect::new(
            self.pos.x - self.size.x / 2.0,
            self.pos.y - self.size.y / 2.0,
            self.size.x,
            self.size.y,
        )
    }
}

/// An enemy bullet.
#[derive(Debug, Clone)]
pub struct Bullet {
    pub pos: Vec2,
    pub vel: Vec2,
    pub radius: f32,
    /// Image name (`assets/battle/bullets/<sprite>.png`); empty → a dot.
    pub sprite: String,
    attack: i32,
    /// Already counted as a near miss (each bullet grazes once).
    grazed: bool,
}

/// Something that happened this frame, for sounds and effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimEvent {
    /// The controlled member took damage.
    Hit,
    /// A bullet passed close by without hitting.
    Graze,
    /// A party shot hit an enemy soul.
    FoeHit,
    /// An enemy went down.
    FoeDown,
    /// The last enemy went down.
    Won,
    /// The last member standing went down.
    Lost,
}

/// A party member's shot.
#[derive(Debug, Clone)]
pub struct Shot {
    pub pos: Vec2,
    pub vel: Vec2,
    /// Fired by a member on their own (drawn smaller).
    pub auto: bool,
    pub tint: (u8, u8, u8),
    attack: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Intro,
    Attack,
    Defense,
    Won,
    Lost,
}

/// A pattern one enemy plays in the current defense phase.
#[derive(Debug, Clone)]
struct Running {
    foe: usize,
    pattern: PatternDef,
    /// Time of each emitter's next volley.
    next: Vec<f32>,
}

pub struct BattleSim {
    pub fighters: Vec<Fighter>,
    pub foes: Vec<Foe>,
    pub bullets: Vec<Bullet>,
    pub shots: Vec<Shot>,
    pub soul: Vec2,
    /// Direction of the last move: where the controlled member shoots.
    pub aim: Vec2,
    /// Index into `fighters` of the controlled member.
    pub current: usize,
    pub phase: Phase,
    /// Seconds since the phase began, and how long it lasts.
    pub phase_time: f32,
    pub phase_len: f32,
    /// Seconds left without damage.
    pub invulnerable: f32,
    switch_cooldown: f32,
    attack_time: f32,
    /// `battle: (...)` from game.ron.
    pub settings: BattleSettings,
    /// What happened in the last [`BattleSim::update`].
    pub events: Vec<SimEvent>,
    patterns: HashMap<String, PatternDef>,
    running: Vec<Running>,
    /// Round-robin target of the automatic shots.
    auto_target: usize,
    rng: u32,
}

impl BattleSim {
    /// `patterns` holds every pattern the enemies use that could be loaded.
    pub fn new(
        fighters: Vec<Fighter>,
        enemies: Vec<(EnemyDef, String)>,
        patterns: HashMap<String, PatternDef>,
        attack_time: f32,
    ) -> Self {
        let n = enemies.len();
        let foes = enemies
            .into_iter()
            .enumerate()
            .map(|(i, (def, name))| Foe {
                hp: def.hp.max(1),
                name,
                def,
                pos: vec2(
                    VIRTUAL_WIDTH as f32 * (i + 1) as f32 / (n + 1) as f32,
                    FOE_Y,
                ),
                size: FOE_SIZE,
                flash: 0.0,
                soul: Vec2::ZERO,
                wander_to: Vec2::ZERO,
                wander_left: 0.0,
                next_pattern: 0,
            })
            .collect();
        let mut sim = Self {
            fighters,
            foes,
            bullets: Vec::new(),
            shots: Vec::new(),
            soul: vec2(ARENA.x + ARENA.w / 2.0, ARENA.y + ARENA.h * 0.75),
            aim: vec2(0.0, -1.0),
            current: 0,
            phase: Phase::Intro,
            phase_time: 0.0,
            phase_len: BattleSettings::default().intro,
            invulnerable: 0.0,
            switch_cooldown: 0.0,
            attack_time: attack_time.max(0.5),
            settings: BattleSettings::default(),
            events: Vec::new(),
            patterns,
            running: Vec::new(),
            auto_target: 0,
            rng: 0x9E37_79B9,
        };
        // Stagger the automatic shots so they do not all fire together.
        for (i, f) in sim.fighters.iter_mut().enumerate() {
            f.auto = f.auto_shot.every * (0.3 + 0.2 * i as f32);
        }
        match sim.first_up(0, 1) {
            Some(i) => sim.current = i,
            None => sim.phase = Phase::Lost,
        }
        if sim.foes.iter().all(Foe::is_down) {
            sim.phase = Phase::Won;
        }
        sim
    }

    /// Uses game.ron's `battle: (...)` instead of the defaults.
    pub fn with_settings(mut self, settings: BattleSettings) -> Self {
        if self.phase == Phase::Intro {
            self.phase_len = settings.intro;
        }
        self.settings = settings;
        self
    }

    pub fn is_over(&self) -> bool {
        matches!(self.phase, Phase::Won | Phase::Lost)
    }

    /// Sum of the enemies' EXP and money.
    pub fn rewards(&self) -> (u64, u64) {
        self.foes
            .iter()
            .fold((0, 0), |(e, m), f| (e + f.def.exp, m + f.def.money))
    }

    /// Where member `i` sits in the party panel.
    pub fn panel_cell(&self, i: usize) -> Rect {
        let n = self.fighters.len().max(1) as f32;
        let w = (VIRTUAL_WIDTH as f32 - 32.0) / n;
        Rect::new(
            16.0 + w * i as f32,
            PANEL_Y,
            w,
            VIRTUAL_HEIGHT as f32 - PANEL_Y - 12.0,
        )
    }

    pub fn update(&mut self, dt: f32, controls: Controls) {
        self.events.clear();
        if self.is_over() {
            return;
        }
        self.phase_time += dt;
        self.invulnerable = (self.invulnerable - dt).max(0.0);
        self.switch_cooldown = (self.switch_cooldown - dt).max(0.0);
        for foe in &mut self.foes {
            foe.flash = (foe.flash - dt).max(0.0);
        }

        if self.phase != Phase::Intro {
            self.move_soul(dt, controls.dir);
            if controls.switch != 0 {
                self.switch(controls.switch);
            }
        }
        match self.phase {
            Phase::Intro => {
                if self.phase_time >= self.phase_len {
                    self.start_attack();
                }
            }
            Phase::Attack => {
                self.fire(dt, controls.fire);
                self.move_foe_souls(dt);
                self.move_shots(dt);
                if self.phase == Phase::Lost {
                    // A chasing soul knocked out the last member.
                } else if self.foes.iter().all(Foe::is_down) {
                    self.set_phase(Phase::Won, 0.0);
                    self.events.push(SimEvent::Won);
                } else if self.phase_time >= self.phase_len {
                    self.start_defense();
                }
            }
            Phase::Defense => {
                self.emit();
                self.move_bullets(dt);
                if self.phase != Phase::Lost && self.phase_time >= self.phase_len {
                    self.start_attack();
                }
            }
            Phase::Won | Phase::Lost => {}
        }
    }

    fn set_phase(&mut self, phase: Phase, len: f32) {
        self.phase = phase;
        self.phase_time = 0.0;
        self.phase_len = len;
        self.shots.clear();
        self.bullets.clear();
        self.running.clear();
    }

    /// The enemies' souls enter the arena along its top, spread evenly.
    fn start_attack(&mut self) {
        self.set_phase(Phase::Attack, self.attack_time);
        let up: Vec<usize> = (0..self.foes.len())
            .filter(|&i| !self.foes[i].is_down())
            .collect();
        for (k, &i) in up.iter().enumerate() {
            let x = ARENA.x + ARENA.w * (k + 1) as f32 / (up.len() + 1) as f32;
            let foe = &mut self.foes[i];
            foe.soul = vec2(x, ARENA.y + 30.0);
            foe.wander_left = 0.0;
        }
    }

    /// Every enemy still standing plays its next pattern; the phase lasts
    /// as long as the longest one. With no patterns at all, it is skipped.
    fn start_defense(&mut self) {
        let mut running = Vec::new();
        for (i, foe) in self.foes.iter_mut().enumerate() {
            if foe.is_down() || foe.def.patterns.is_empty() {
                continue;
            }
            let id = &foe.def.patterns[foe.next_pattern % foe.def.patterns.len()];
            foe.next_pattern += 1;
            if let Some(p) = self.patterns.get(id) {
                running.push(Running {
                    foe: i,
                    next: p.emitters.iter().map(|e| e.start).collect(),
                    pattern: p.clone(),
                });
            }
        }
        if running.is_empty() {
            self.start_attack();
            return;
        }
        let len = running
            .iter()
            .map(|r| r.pattern.duration)
            .fold(0.0, f32::max);
        self.set_phase(Phase::Defense, len);
        self.running = running;
    }

    fn move_soul(&mut self, dt: f32, dir: Vec2) {
        let dir = dir.normalize_or_zero();
        if dir != Vec2::ZERO {
            self.aim = dir;
        }
        // 6: keep the whole soul image inside.
        self.soul = in_arena(self.soul + dir * self.settings.soul_speed * dt, 6.0);
    }

    /// Moves every enemy soul by its behaviour. A chasing soul that
    /// touches the player's soul hurts like a bullet.
    fn move_foe_souls(&mut self, dt: f32) {
        let player = self.soul;
        let mut touched = None;
        for i in 0..self.foes.len() {
            if self.foes[i].is_down() {
                continue;
            }
            let def = self.foes[i].def.soul.clone();
            let pos = self.foes[i].soul;
            let away = pos - player;
            let dir = match def.behavior {
                SoulBehavior::Chase => -away.normalize_or_zero(),
                SoulBehavior::Flee if away.length() < def.flee_range => {
                    let run = away.normalize_or(vec2(1.0, 0.0));
                    flee_dir(pos, run, def.radius)
                }
                SoulBehavior::Flee | SoulBehavior::Wander => self.wander_dir(i, dt),
            };
            let next = in_arena(pos + dir * def.speed * dt, def.radius);
            self.foes[i].soul = next;
            if def.behavior == SoulBehavior::Chase
                && next.distance(player) < def.radius + self.settings.soul_radius
            {
                touched = Some(self.foes[i].def.attack);
            }
        }
        if let Some(attack) = touched {
            if self.invulnerable <= 0.0 {
                self.take_hit(attack);
            }
        }
    }

    /// Towards a random point of the arena, picked anew when reached or
    /// after the soul's `wander_time`.
    fn wander_dir(&mut self, i: usize, dt: f32) -> Vec2 {
        let r = self.foes[i].def.soul.radius;
        self.foes[i].wander_left -= dt;
        if self.foes[i].wander_left <= 0.0
            || self.foes[i].soul.distance(self.foes[i].wander_to) < 4.0
        {
            let to = vec2(
                ARENA.x + r + self.random() * (ARENA.w - 2.0 * r),
                ARENA.y + r + self.random() * (ARENA.h - 2.0 * r),
            );
            let foe = &mut self.foes[i];
            foe.wander_to = to;
            foe.wander_left = foe.def.soul.wander_time.max(0.1);
        }
        let foe = &self.foes[i];
        (foe.wander_to - foe.soul).normalize_or_zero()
    }

    /// The next member in `step` direction who is not down, starting at
    /// `from` itself.
    fn first_up(&self, from: usize, step: i32) -> Option<usize> {
        let n = self.fighters.len() as i32;
        (0..n)
            .map(|k| (from as i32 + k * step).rem_euclid(n) as usize)
            .find(|&i| !self.fighters[i].is_down())
    }

    fn switch(&mut self, step: i32) {
        if self.switch_cooldown > 0.0 {
            return;
        }
        let n = self.fighters.len() as i32;
        let start = (self.current as i32 + step).rem_euclid(n) as usize;
        if let Some(i) = self.first_up(start, step) {
            if i != self.current {
                self.current = i;
                self.switch_cooldown = self.settings.switch_cooldown;
            }
        }
    }

    fn fire(&mut self, dt: f32, held: bool) {
        // The controlled member shoots from the soul, the way it last moved.
        let (soul, aim) = (self.soul, self.aim.y.atan2(self.aim.x).to_degrees());
        let f = &mut self.fighters[self.current];
        f.reload = (f.reload - dt).max(0.0);
        if held && f.reload <= 0.0 {
            f.reload = f.shot.every.max(0.05);
            for angle in fan(aim, f.shot.count, f.shot.spread_deg) {
                self.shots.push(Shot {
                    pos: soul,
                    vel: dir_deg(angle) * f.shot.speed,
                    auto: false,
                    tint: f.tint,
                    attack: f.attack as f32 * f.shot.power,
                });
            }
        }
        // The others fire on their own from their panel cell.
        for i in 0..self.fighters.len() {
            if i == self.current || self.fighters[i].is_down() {
                continue;
            }
            self.fighters[i].auto -= dt;
            if self.fighters[i].auto > 0.0 {
                continue;
            }
            self.fighters[i].auto += self.fighters[i].auto_shot.every.max(0.05);
            let Some(target) = self.next_target() else {
                return;
            };
            let cell = self.panel_cell(i);
            let from = vec2(cell.x + cell.w / 2.0, cell.y);
            let f = &self.fighters[i];
            self.shots.push(Shot {
                pos: from,
                vel: (self.foes[target].soul - from).normalize_or_zero() * f.auto_shot.speed,
                auto: true,
                tint: f.tint,
                attack: f.attack as f32 * f.auto_shot.power,
            });
        }
    }

    fn next_target(&mut self) -> Option<usize> {
        let n = self.foes.len();
        let i = (0..n)
            .map(|k| (self.auto_target + k) % n)
            .find(|&i| !self.foes[i].is_down())?;
        self.auto_target = i + 1;
        Some(i)
    }

    fn move_shots(&mut self, dt: f32) {
        // Borrow `foes` on its own first: the closure below needs it while
        // `self.shots` is borrowed by `retain_mut`. Two different fields may
        // be borrowed mutably at once; all of `self` could not.
        let foes = &mut self.foes;
        let events = &mut self.events;
        self.shots.retain_mut(|s| {
            s.pos += s.vel * dt;
            // Only the enemies' souls can be hit, not their pictures.
            if let Some(foe) = foes
                .iter_mut()
                .find(|f| !f.is_down() && f.soul.distance(s.pos) < f.def.soul.radius + SHOT_RADIUS)
            {
                foe.hp -= damage(s.attack, foe.def.defense);
                foe.flash = 0.15;
                events.push(if foe.is_down() {
                    SimEvent::FoeDown
                } else {
                    SimEvent::FoeHit
                });
                return false;
            }
            // The soul's own shots end at the arena wall; the others fly in
            // from the party panel.
            if s.auto {
                on_screen(s.pos)
            } else {
                ARENA.contains(s.pos)
            }
        });
    }

    fn emit(&mut self) {
        let t = self.phase_time;
        let mut volleys: Vec<(usize, Emitter)> = Vec::new();
        for r in &mut self.running {
            for (k, e) in r.pattern.emitters.iter().enumerate() {
                while r.next[k] <= t && r.next[k] < r.pattern.duration {
                    volleys.push((r.foe, e.clone()));
                    r.next[k] = if e.every > 0.0 {
                        r.next[k] + e.every
                    } else {
                        f32::INFINITY
                    };
                }
            }
        }
        for (foe, e) in volleys {
            self.volley(foe, &e);
        }
    }

    fn volley(&mut self, foe: usize, e: &Emitter) {
        let (foe_pos, foe_h, attack) = {
            let f = &self.foes[foe];
            (f.pos, f.size.y, f.def.attack)
        };
        let gap = 8.0;
        let (origin, inward) = match e.at {
            EmitFrom::Enemy => (foe_pos + vec2(0.0, foe_h / 2.0), 90.0),
            EmitFrom::Top => (vec2(ARENA.x + self.random() * ARENA.w, ARENA.y - gap), 90.0),
            EmitFrom::Bottom => (
                vec2(ARENA.x + self.random() * ARENA.w, ARENA.y + ARENA.h + gap),
                270.0,
            ),
            EmitFrom::Left => (vec2(ARENA.x - gap, ARENA.y + self.random() * ARENA.h), 0.0),
            EmitFrom::Right => (
                vec2(ARENA.x + ARENA.w + gap, ARENA.y + self.random() * ARENA.h),
                180.0,
            ),
        };
        let base = match e.aim {
            Aim::AtPlayer => {
                let d = self.soul - origin;
                d.y.atan2(d.x).to_degrees()
            }
            Aim::Inward => inward,
            Aim::Angle(a) => a,
        };
        for angle in fan(base, e.count, e.spread_deg) {
            self.bullets.push(Bullet {
                pos: origin,
                vel: dir_deg(angle) * e.speed,
                radius: e.radius,
                sprite: e.bullet.clone(),
                attack,
                grazed: false,
            });
        }
    }

    fn move_bullets(&mut self, dt: f32) {
        let mut hit = None;
        let (soul, safe) = (self.soul, self.invulnerable > 0.0);
        let soul_radius = self.settings.soul_radius;
        let graze_range = self.settings.graze_range;
        let mut grazed = false;
        self.bullets.retain_mut(|b| {
            b.pos += b.vel * dt;
            let dist = b.pos.distance(soul);
            if !safe && hit.is_none() && dist < b.radius + soul_radius {
                hit = Some(b.attack);
                return false;
            }
            // Near misses only count while the soul can be hurt.
            if !safe && !b.grazed && dist < b.radius + soul_radius + graze_range {
                b.grazed = true;
                grazed = true;
            }
            on_screen(b.pos)
        });
        if grazed {
            self.events.push(SimEvent::Graze);
        }
        if let Some(attack) = hit {
            self.take_hit(attack);
        }
    }

    /// Damage goes to the controlled member. One who drops to 0 is down:
    /// the soul moves on to the next member standing, or the battle is lost.
    fn take_hit(&mut self, attack: i32) {
        let f = &mut self.fighters[self.current];
        let dmg = damage(attack as f32, f.defense);
        f.hp = (f.hp - dmg).max(0);
        f.damage_taken += dmg as u64;
        self.invulnerable = self.settings.invulnerable;
        self.events.push(SimEvent::Hit);
        if f.is_down() {
            match self.first_up(self.current, 1) {
                Some(i) => self.current = i,
                None => {
                    self.set_phase(Phase::Lost, 0.0);
                    self.events.push(SimEvent::Lost);
                }
            }
        }
    }

    /// 0.0..1.0, deterministic (xorshift), so battles replay the same way.
    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// `count` angles spread evenly over `spread` degrees around `base`.
fn fan(base: f32, count: u32, spread: f32) -> Vec<f32> {
    match count {
        0 => Vec::new(),
        1 => vec![base],
        n => (0..n)
            .map(|i| base - spread / 2.0 + spread * i as f32 / (n - 1) as f32)
            .collect(),
    }
}

fn dir_deg(deg: f32) -> Vec2 {
    let r = deg.to_radians();
    vec2(r.cos(), r.sin())
}

/// `p` moved inside the arena, `margin` pixels from its walls.
fn in_arena(p: Vec2, margin: f32) -> Vec2 {
    vec2(
        p.x.clamp(ARENA.x + margin, ARENA.x + ARENA.w - margin),
        p.y.clamp(ARENA.y + margin, ARENA.y + ARENA.h - margin),
    )
}

/// A fleeing soul's direction: straight away from the player, but along
/// a wall instead of into it, so it slips sideways out of reach. In a
/// corner it is stuck: the player has cornered it.
fn flee_dir(pos: Vec2, run: Vec2, r: f32) -> Vec2 {
    let near = 4.0;
    let mut d = run;
    let centre = vec2(ARENA.x + ARENA.w / 2.0, ARENA.y + ARENA.h / 2.0);
    let at_left = pos.x - (ARENA.x + r) < near && d.x < 0.0;
    let at_right = (ARENA.x + ARENA.w - r) - pos.x < near && d.x > 0.0;
    if at_left || at_right {
        d.x = 0.0;
        if d.y.abs() < 0.3 {
            d.y = side(run.y, centre.y - pos.y);
        }
    }
    let at_top = pos.y - (ARENA.y + r) < near && d.y < 0.0;
    let at_bottom = (ARENA.y + ARENA.h - r) - pos.y < near && d.y > 0.0;
    if at_top || at_bottom {
        d.y = 0.0;
        if d.x.abs() < 0.3 && !(at_left || at_right) {
            d.x = side(run.x, centre.x - pos.x);
        }
    }
    d.normalize_or_zero()
}

/// Which way to slide along a wall: the side away from the player, or
/// towards the middle when the player is straight ahead. Deciding by the
/// player keeps the choice steady; by the middle alone, a soul right at
/// the middle would flip every frame.
fn side(away: f32, to_middle: f32) -> f32 {
    if away.abs() > 0.01 {
        away.signum()
    } else {
        to_middle.signum()
    }
}

fn on_screen(p: Vec2) -> bool {
    let m = 32.0;
    p.x > -m && p.y > -m && p.x < VIRTUAL_WIDTH as f32 + m && p.y < VIRTUAL_HEIGHT as f32 + m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter(id: &str, hp: i32) -> Fighter {
        Fighter::new(id, id.into(), hp, hp, 10, 0, ShotDef::default(), None)
    }

    /// An enemy whose soul stands still, right above the player's soul.
    fn enemy(hp: i32, patterns: &[&str]) -> (EnemyDef, String) {
        let def = EnemyDef {
            hp,
            attack: 5,
            patterns: patterns.iter().map(|s| s.to_string()).collect(),
            soul: data::EnemySoulDef {
                behavior: SoulBehavior::Wander,
                speed: 0.0,
                ..Default::default()
            },
            ..EnemyDef::fallback("e")
        };
        (def, "e".into())
    }

    fn moving_enemy(behavior: SoulBehavior, speed: f32) -> (EnemyDef, String) {
        let (mut def, name) = enemy(1000, &[]);
        def.soul.behavior = behavior;
        def.soul.speed = speed;
        (def, name)
    }

    fn attack_phase(party: Vec<Fighter>, foe: (EnemyDef, String)) -> BattleSim {
        let mut sim = BattleSim::new(party, vec![foe], HashMap::new(), 60.0);
        run(&mut sim, Controls::default(), |s| s.phase == Phase::Attack);
        sim
    }

    const FIRE: Controls = Controls {
        dir: Vec2::ZERO,
        fire: true,
        switch: 0,
    };

    fn rain() -> HashMap<String, PatternDef> {
        let p = PatternDef {
            id: "rain".into(),
            duration: 3.0,
            emitters: vec![Emitter {
                at: EmitFrom::Enemy,
                every: 0.1,
                count: 3,
                spread_deg: 20.0,
                speed: 400.0,
                aim: Aim::AtPlayer,
                radius: 6.0,
                ..Emitter::default()
            }],
        };
        HashMap::from([("rain".to_string(), p)])
    }

    /// Runs frames until `until` holds (or 60 s pass).
    fn run(sim: &mut BattleSim, c: Controls, mut until: impl FnMut(&BattleSim) -> bool) {
        for _ in 0..3600 {
            if until(sim) {
                return;
            }
            sim.update(1.0 / 60.0, c);
        }
        panic!("condition never met; phase {:?}", sim.phase);
    }

    #[test]
    fn shooting_the_enemy_wins() {
        let mut sim = BattleSim::new(
            vec![fighter("a", 10)],
            vec![enemy(25, &[])],
            HashMap::new(),
            6.0,
        );
        assert_eq!(sim.phase, Phase::Intro);
        let mut seen = Vec::new();
        run(&mut sim, FIRE, |s| {
            seen.extend(s.events.iter().copied());
            s.phase == Phase::Won
        });
        assert!(seen.contains(&SimEvent::FoeHit));
        assert_eq!(seen.iter().filter(|e| **e == SimEvent::FoeDown).count(), 1);
        assert_eq!(seen.last(), Some(&SimEvent::Won));
        assert!(sim.foes[0].is_down());
        assert_eq!(sim.rewards(), (5, 0));
    }

    #[test]
    fn others_attack_on_their_own() {
        let party = vec![fighter("a", 10), fighter("b", 10)];
        let mut sim = BattleSim::new(party, vec![enemy(1000, &[])], HashMap::new(), 6.0);
        run(&mut sim, Controls::default(), |s| s.phase == Phase::Attack);
        run(&mut sim, Controls::default(), |s| s.foes[0].hp < 1000);
        assert!(sim.shots.iter().all(|s| s.auto) || sim.shots.is_empty());
    }

    #[test]
    fn without_patterns_the_defense_phase_is_skipped() {
        let mut sim = BattleSim::new(
            vec![fighter("a", 10)],
            vec![enemy(1000, &["yok"])],
            HashMap::new(),
            1.0,
        );
        for _ in 0..600 {
            sim.update(1.0 / 60.0, Controls::default());
            assert_ne!(sim.phase, Phase::Defense);
        }
    }

    #[test]
    fn bullets_hurt_the_controlled_member_then_the_next_and_lose() {
        let party = vec![fighter("a", 5), fighter("b", 5)];
        let mut sim = BattleSim::new(party, vec![enemy(1000, &["rain"])], rain(), 0.5);
        run(&mut sim, Controls::default(), |s| s.phase == Phase::Defense);
        assert_eq!(sim.current, 0);
        run(&mut sim, Controls::default(), |s| s.fighters[0].is_down());
        assert_eq!(sim.current, 1, "the soul moves to the next member");
        assert_eq!(sim.fighters[0].damage_taken, 5);
        run(&mut sim, Controls::default(), |s| s.phase == Phase::Lost);
        assert!(sim.fighters.iter().all(Fighter::is_down));
        assert!(sim.events.contains(&SimEvent::Lost));
    }

    #[test]
    fn hits_leave_a_moment_of_safety() {
        let mut sim = BattleSim::new(
            vec![fighter("a", 100)],
            vec![enemy(1000, &["rain"])],
            rain(),
            0.5,
        );
        run(&mut sim, Controls::default(), |s| s.fighters[0].hp < 100);
        let hp = sim.fighters[0].hp;
        for _ in 0..30 {
            sim.update(1.0 / 60.0, Controls::default());
        }
        assert_eq!(sim.fighters[0].hp, hp, "no damage while invulnerable");
    }

    #[test]
    fn switching_skips_members_who_are_down() {
        let party = vec![fighter("a", 5), fighter("b", 0), fighter("c", 5)];
        let mut sim = BattleSim::new(party, vec![enemy(1000, &[])], HashMap::new(), 6.0);
        run(&mut sim, Controls::default(), |s| s.phase == Phase::Attack);
        let next = Controls {
            switch: 1,
            ..Default::default()
        };
        sim.update(0.016, next);
        assert_eq!(sim.current, 2);
        // Cooldown: an immediate second switch does nothing.
        sim.update(0.016, next);
        assert_eq!(sim.current, 2);
        run(&mut sim, next, |s| s.current == 0);
        let prev = Controls {
            switch: -1,
            ..Default::default()
        };
        run(&mut sim, prev, |s| s.current == 2);
    }

    #[test]
    fn a_party_that_starts_down_loses() {
        let sim = BattleSim::new(
            vec![fighter("a", 0)],
            vec![enemy(10, &[])],
            HashMap::new(),
            6.0,
        );
        assert_eq!(sim.phase, Phase::Lost);
    }

    #[test]
    fn volleys_fan_out() {
        assert_eq!(fan(90.0, 3, 60.0), [60.0, 90.0, 120.0]);
        assert_eq!(fan(10.0, 1, 60.0), [10.0]);
        let mut sim = BattleSim::new(
            vec![fighter("a", 100)],
            vec![enemy(1000, &["rain"])],
            rain(),
            0.5,
        );
        run(&mut sim, Controls::default(), |s| s.phase == Phase::Defense);
        sim.update(0.001, Controls::default());
        assert_eq!(sim.bullets.len(), 3);
    }

    #[test]
    fn only_the_soul_can_be_hit() {
        let mut sim = attack_phase(vec![fighter("a", 10)], enemy(1000, &[]));
        // Soul off to the side: shots straight up pass the picture by.
        sim.foes[0].soul = vec2(ARENA.x + 10.0, ARENA.y + 10.0);
        for _ in 0..120 {
            sim.update(1.0 / 60.0, FIRE);
        }
        assert_eq!(sim.foes[0].hp, 1000);
    }

    #[test]
    fn shots_follow_the_last_move() {
        let mut sim = attack_phase(vec![fighter("a", 10)], enemy(1000, &[]));
        assert!(sim.aim.y < 0.0, "up at first");
        let right = Controls {
            dir: vec2(1.0, 0.0),
            ..Default::default()
        };
        sim.update(1.0 / 60.0, right);
        sim.update(1.0 / 60.0, FIRE);
        let shot = sim.shots.iter().find(|s| !s.auto).unwrap();
        assert!(shot.vel.x > 0.0 && shot.vel.y.abs() < 0.001);
    }

    #[test]
    fn fleeing_souls_run_and_slide_along_walls() {
        let mut sim = attack_phase(
            vec![fighter("a", 10)],
            moving_enemy(SoulBehavior::Flee, 80.0),
        );
        let start = sim.foes[0].soul.distance(sim.soul);
        for _ in 0..30 {
            sim.update(1.0 / 60.0, Controls::default());
        }
        assert!(sim.foes[0].soul.distance(sim.soul) > start);
        // Pushed against the top wall, it slips sideways.
        sim.foes[0].soul = vec2(ARENA.x + ARENA.w / 2.0, ARENA.y + 8.0);
        sim.soul = sim.foes[0].soul + vec2(-5.0, 30.0);
        let x = sim.foes[0].soul.x;
        for _ in 0..10 {
            sim.update(1.0 / 60.0, Controls::default());
        }
        assert!(
            sim.foes[0].soul.x > x + 5.0,
            "{} -> {:?}, player {:?}",
            x,
            sim.foes[0].soul,
            sim.soul
        );
    }

    #[test]
    fn chasing_souls_hurt_on_touch() {
        let mut sim = attack_phase(
            vec![fighter("a", 100)],
            moving_enemy(SoulBehavior::Chase, 120.0),
        );
        run(&mut sim, Controls::default(), |s| s.fighters[0].hp < 100);
        assert_eq!(sim.phase, Phase::Attack);
    }

    #[test]
    fn wandering_souls_stay_in_the_arena() {
        let mut sim = attack_phase(
            vec![fighter("a", 10)],
            moving_enemy(SoulBehavior::Wander, 200.0),
        );
        let r = sim.foes[0].def.soul.radius;
        for _ in 0..600 {
            sim.update(1.0 / 60.0, Controls::default());
            let p = sim.foes[0].soul;
            assert!(p.x >= ARENA.x + r && p.x <= ARENA.x + ARENA.w - r);
            assert!(p.y >= ARENA.y + r && p.y <= ARENA.y + ARENA.h - r);
        }
    }

    #[test]
    fn game_settings_and_auto_shots_come_from_data() {
        let settings = BattleSettings {
            soul_speed: 0.0,
            intro: 0.1,
            ..BattleSettings::default()
        };
        let mut slow = fighter("b", 10);
        slow.auto_shot.every = 100.0;
        let party = vec![fighter("a", 10), slow];
        let mut sim = BattleSim::new(party, vec![enemy(1000, &[])], HashMap::new(), 60.0)
            .with_settings(settings);
        sim.update(0.2, Controls::default());
        assert_eq!(sim.phase, Phase::Attack, "intro of 0.1 s is over");
        let start = sim.soul;
        let right = Controls {
            dir: vec2(1.0, 0.0),
            ..Default::default()
        };
        for _ in 0..60 {
            sim.update(1.0 / 60.0, right);
        }
        assert_eq!(sim.soul, start, "soul_speed 0 keeps it still");
        assert!(sim.shots.is_empty(), "b's auto shot waits 100 s");
    }

    #[test]
    fn hits_and_near_misses_are_reported() {
        let mut sim = BattleSim::new(
            vec![fighter("a", 100)],
            vec![enemy(1000, &["rain"])],
            rain(),
            0.5,
        );
        let mut seen = Vec::new();
        for _ in 0..600 {
            sim.update(1.0 / 60.0, Controls::default());
            seen.extend(sim.events.iter().copied());
        }
        assert!(seen.contains(&SimEvent::Hit));
        // The fan of three: the side bullets pass close by.
        assert!(seen.contains(&SimEvent::Graze));
        // Events are per frame.
        sim.update(0.0, Controls::default());
        assert!(sim.events.len() <= 2);
    }
}
