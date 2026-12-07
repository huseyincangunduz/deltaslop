//! The `Combat` mode (DESIGN.md §9, COMBAT.md): loads an encounter, runs
//! [`sim::BattleSim`] with the player's input and draws it. The game reads
//! the result when [`BattleScene::update`] returns an outcome.

pub mod sim;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use data::{CharacterDef, EncounterDef, EnemyDef, GameConfig, GameState, PatternDef};
use macroquad::prelude::*;
use story::BattleOutcome;

use crate::assets::{draw_missing, TextureCache};
use crate::input::{Action, InputState};
use crate::lang::Texts;
use crate::novel::draw_cover;
use crate::screen::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::ui::{draw_panel, Painter, DIM, PAD};
use sim::{BattleSim, Controls, Fighter, Phase, SimEvent, ARENA, SHOT_RADIUS};

/// The engine never lets more than this many members fight at once.
pub const MAX_FIGHTERS: u32 = 20;
/// Seconds after the end before the result can be confirmed.
const RESULT_DELAY: f32 = 0.6;
/// Shortest gap between two graze sounds (and two enemy hit sounds), so
/// many bullets or shots at once do not turn into a buzz.
const GRAZE_SOUND_GAP: f32 = 0.08;

pub struct BattleScene {
    sim: BattleSim,
    painter: Painter,
    textures: TextureCache,
    battle_dir: PathBuf,
    background: String,
    soul_sprite: String,
    /// Seconds since the battle ended.
    over_for: f32,
    /// EXP and money the win brings, for the result box.
    rewards: (u64, u64),
    /// Sound effects to play, taken by the game each frame.
    sounds: Vec<String>,
    /// Seconds since the last graze / enemy hit sound.
    since_graze: f32,
    since_foe_hit: f32,
}

impl BattleScene {
    /// `None` (and a warning) when the encounter does not exist.
    pub fn start(
        game_dir: &Path,
        config: &GameConfig,
        state: &GameState,
        texts: &Texts,
        painter: Painter,
        encounter: &str,
    ) -> Option<(Self, String)> {
        let enc = match EncounterDef::load(game_dir, encounter) {
            Ok(Some(e)) => e,
            Ok(None) => {
                log::warn!(
                    "battle {encounter}: data/encounters/{encounter}.ron veya data/enemies/{encounter}.ron yok, savaş kazanılmış sayıldı / \
                     no such encounter or enemy, the battle counts as won"
                );
                return None;
            }
            Err(e) => {
                log::error!("{e}; savaş kazanılmış sayıldı / the battle counts as won");
                return None;
            }
        };

        let max = config.battle_party_max.clamp(1, MAX_FIGHTERS) as usize;
        if config.battle_party_max > MAX_FIGHTERS {
            log::warn!(
                "game.ron: battle_party_max en fazla {MAX_FIGHTERS} olabilir / can be at most {MAX_FIGHTERS}"
            );
        }
        let fighters = state
            .party
            .iter()
            .take(max)
            .map(|id| {
                let def = CharacterDef::load(game_dir, id).unwrap_or_else(|e| {
                    log::error!("{e}");
                    CharacterDef::fallback(id)
                });
                let m = state.members.get(id).cloned().unwrap_or_default();
                let mut f = Fighter::new(
                    id,
                    texts.character(id),
                    m.hp,
                    m.max_hp,
                    def.attack,
                    def.defense,
                    def.shot,
                    def.soul_tint,
                );
                f.auto_shot = def.auto_shot;
                f
            })
            .collect();

        let mut patterns = HashMap::new();
        let enemies: Vec<(EnemyDef, String)> = enc
            .enemies
            .iter()
            .map(|id| {
                let def = EnemyDef::load(game_dir, id).unwrap_or_else(|e| {
                    log::error!("{e}");
                    EnemyDef::fallback(id)
                });
                for p in &def.patterns {
                    if patterns.contains_key(p) {
                        continue;
                    }
                    match PatternDef::load(game_dir, p) {
                        Ok(Some(pat)) => {
                            patterns.insert(p.clone(), pat);
                        }
                        Ok(None) => log::warn!(
                            "data/patterns/{p}.ron: desen yok, atlanıyor / pattern missing, skipped"
                        ),
                        Err(e) => log::error!("{e}"),
                    }
                }
                let name = texts.enemy(&def);
                (def, name)
            })
            .collect();
        if enemies.is_empty() {
            log::warn!("battle {encounter}: düşman yok / no enemies");
        }

        let mut scene = Self {
            sim: BattleSim::new(fighters, enemies, patterns, enc.attack_time)
                .with_settings(config.battle.clone()),
            painter,
            textures: TextureCache::default(),
            battle_dir: game_dir.join("assets").join("battle"),
            background: enc.background,
            soul_sprite: config.soul_sprite.clone(),
            over_for: 0.0,
            rewards: (0, 0),
            sounds: Vec::new(),
            since_graze: GRAZE_SOUND_GAP,
            since_foe_hit: GRAZE_SOUND_GAP,
        };
        scene.textures.set_locales(texts.asset_locales());
        // Enemies are as big as their image.
        for i in 0..scene.sim.foes.len() {
            let sprite = scene.sim.foes[i].def.sprite.clone();
            if let Some(tex) = scene.texture(&sprite) {
                scene.sim.foes[i].size = tex.size();
            }
        }
        scene.rewards = scene.sim.rewards();
        Some((scene, enc.music))
    }

    /// One frame. Returns the outcome once the player has seen the result.
    pub fn update(&mut self, input: &InputState, dt: f32) -> Option<BattleOutcome> {
        let axis =
            |neg, pos| f32::from(u8::from(input.held(pos))) - f32::from(u8::from(input.held(neg)));
        // Shift + left/right switches members instead of moving sideways.
        let shift = input.held(Action::Run);
        let mut switch = i32::from(input.pressed(Action::NextMember))
            - i32::from(input.pressed(Action::PrevMember));
        if shift {
            switch +=
                i32::from(input.pressed(Action::Right)) - i32::from(input.pressed(Action::Left));
        }
        let controls = Controls {
            dir: vec2(
                if shift {
                    0.0
                } else {
                    axis(Action::Left, Action::Right)
                },
                axis(Action::Up, Action::Down),
            ),
            fire: input.held(Action::Confirm),
            switch: switch.signum(),
        };
        self.sim.update(dt, controls);
        self.queue_sounds(dt);

        if !self.sim.is_over() {
            return None;
        }
        self.over_for += dt;
        if self.over_for >= RESULT_DELAY && input.pressed(Action::Confirm) {
            return Some(match self.sim.phase {
                Phase::Won => BattleOutcome::Win,
                _ => BattleOutcome::Lose,
            });
        }
        None
    }

    /// Turns this frame's events into sound effect ids from game.ron.
    fn queue_sounds(&mut self, dt: f32) {
        self.since_graze += dt;
        self.since_foe_hit += dt;
        let settings = &self.sim.settings;
        for event in &self.sim.events {
            let id = match event {
                SimEvent::Hit => &settings.hit_sfx,
                SimEvent::Graze if self.since_graze >= GRAZE_SOUND_GAP => {
                    self.since_graze = 0.0;
                    &settings.graze_sfx
                }
                SimEvent::Graze => continue,
                SimEvent::FoeHit if self.since_foe_hit >= GRAZE_SOUND_GAP => {
                    self.since_foe_hit = 0.0;
                    &settings.foe_hit_sfx
                }
                SimEvent::FoeHit => continue,
                SimEvent::FoeDown => &settings.foe_down_sfx,
                SimEvent::Won => &settings.win_sfx,
                SimEvent::Lost => &settings.lose_sfx,
            };
            if !id.is_empty() {
                self.sounds.push(id.clone());
            }
        }
    }

    /// Sound effects to play now; the list is emptied. `mem::take` moves
    /// the vector out and leaves an empty one behind, without copying.
    pub fn take_sounds(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sounds)
    }

    /// HP after the battle and the damage each member took.
    /// `impl Iterator` hides the concrete iterator type: callers can loop
    /// over it without knowing that it walks a `Vec`.
    pub fn results(&self) -> impl Iterator<Item = &Fighter> {
        self.sim.fighters.iter()
    }

    pub fn rewards(&self) -> (u64, u64) {
        self.rewards
    }

    pub fn phase(&self) -> Phase {
        self.sim.phase
    }

    fn texture(&mut self, name: &str) -> Option<Texture2D> {
        if name.is_empty() {
            return None;
        }
        let path = self.battle_dir.join(format!("{name}.png"));
        self.textures.get(&path)
    }

    pub fn draw(&mut self, texts: &Texts, config: &GameConfig) {
        let (w, h) = (VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32);
        draw_rectangle(0.0, 0.0, w, h, BLACK);
        let bg = format!("bg/{}", self.background);
        if !self.background.is_empty() {
            if let Some(tex) = self.texture(&bg) {
                draw_cover(&tex, w, h);
            }
        }
        self.draw_foes();
        self.draw_arena(texts);
        self.draw_party();
        if self.sim.is_over() {
            self.draw_result(texts, config);
        }
    }

    fn draw_foes(&mut self) {
        for i in 0..self.sim.foes.len() {
            let foe = self.sim.foes[i].clone();
            if foe.is_down() {
                continue;
            }
            let r = foe.rect();
            match self.texture(&foe.def.sprite) {
                Some(tex) => {
                    // A hit flashes the enemy: drawn brighter and see-through.
                    let color = if foe.flash > 0.0 {
                        Color::new(1.0, 1.0, 1.0, 0.5)
                    } else {
                        WHITE
                    };
                    draw_texture(&tex, r.x.round(), r.y.round(), color);
                }
                None => draw_missing(r.x, r.y, r.w, r.h),
            }
            let p = &self.painter;
            let name_w = p.width(&foe.name);
            p.text(&foe.name, foe.pos.x - name_w / 2.0, r.y - 6.0, WHITE);
            let bar = Rect::new(foe.pos.x - 40.0, r.y + r.h + 6.0, 80.0, 6.0);
            hp_bar(
                bar,
                foe.hp,
                foe.def.hp.max(1),
                Color::from_rgba(230, 80, 80, 255),
            );
        }
    }

    fn draw_arena(&mut self, texts: &Texts) {
        let a = ARENA;
        draw_rectangle(a.x, a.y, a.w, a.h, Color::new(0.0, 0.0, 0.0, 0.85));
        draw_rectangle_lines(a.x - 2.0, a.y - 2.0, a.w + 4.0, a.h + 4.0, 3.0, WHITE);

        // Phase label and time bar above the box.
        let (key, color) = match self.sim.phase {
            Phase::Attack => ("battle_attack", YELLOW),
            Phase::Defense => ("battle_defend", SKYBLUE),
            _ => ("", WHITE),
        };
        if !key.is_empty() {
            let left = 1.0 - (self.sim.phase_time / self.sim.phase_len).min(1.0);
            draw_rectangle(a.x, a.y - 10.0, a.w * left, 4.0, color);
            self.painter.text(&texts.ui(key), a.x, a.y - 16.0, color);
        }
        if self.sim.phase == Phase::Intro {
            let names: Vec<&str> = self.sim.foes.iter().map(|f| f.name.as_str()).collect();
            let line = texts
                .ui("battle_intro")
                .replace("{name}", &group_names(&names));
            draw_message_box(&self.painter, &[(line, WHITE)]);
        }

        for s in &self.sim.shots {
            let (r, g, b) = s.tint;
            let radius = if s.auto {
                SHOT_RADIUS - 1.0
            } else {
                SHOT_RADIUS
            };
            draw_circle(s.pos.x, s.pos.y, radius, Color::from_rgba(r, g, b, 255));
        }
        for i in 0..self.sim.bullets.len() {
            let b = self.sim.bullets[i].clone();
            match self.texture(&format!("bullets/{}", b.sprite)) {
                Some(tex) if !b.sprite.is_empty() => {
                    let (tw, th) = (tex.width(), tex.height());
                    draw_texture_ex(
                        &tex,
                        (b.pos.x - tw / 2.0).round(),
                        (b.pos.y - th / 2.0).round(),
                        WHITE,
                        DrawTextureParams {
                            // Images point right; turn them where they fly.
                            rotation: b.vel.y.atan2(b.vel.x),
                            ..Default::default()
                        },
                    );
                }
                _ => draw_circle(b.pos.x, b.pos.y, b.radius, WHITE),
            }
        }

        if self.sim.phase == Phase::Attack {
            self.draw_foe_souls();
        }
        if self.sim.phase != Phase::Intro {
            self.draw_soul();
        }
    }

    /// Enemy souls: a coloured ball with a dark core, white while hit.
    fn draw_foe_souls(&self) {
        for foe in self.sim.foes.iter().filter(|f| !f.is_down()) {
            let r = foe.def.soul.radius;
            let (cr, cg, cb) = foe.def.soul.color.unwrap_or((230, 70, 70));
            let color = if foe.flash > 0.0 {
                WHITE
            } else {
                Color::from_rgba(cr, cg, cb, 255)
            };
            let p = foe.soul;
            draw_circle(p.x, p.y, r, color);
            draw_circle(p.x, p.y, r * 0.4, Color::new(0.1, 0.05, 0.1, 1.0));
        }
    }

    fn draw_soul(&mut self) {
        let (r, g, b) = self.sim.fighters[self.sim.current].tint;
        if self.sim.phase == Phase::Attack {
            self.draw_aim(Color::from_rgba(r, g, b, 220));
        }
        // Blinks while it cannot be hurt.
        let blink = self.sim.invulnerable > 0.0
            && ((self.sim.invulnerable / self.sim.settings.invulnerable.max(0.01) * 10.0) as i32)
                % 2
                == 0;
        if blink || self.sim.phase == Phase::Lost {
            return;
        }
        let tint = Color::from_rgba(r, g, b, 255);
        let p = self.sim.soul;
        let sprite = self.soul_sprite.clone();
        if let Some(tex) = self.texture(&sprite) {
            draw_texture(
                &tex,
                (p.x - tex.width() / 2.0).round(),
                (p.y - tex.height() / 2.0).round(),
                tint,
            );
        } else {
            // Built-in soul: a small diamond.
            let s = 6.0;
            draw_triangle(
                vec2(p.x, p.y - s),
                vec2(p.x - s, p.y),
                vec2(p.x + s, p.y),
                tint,
            );
            draw_triangle(
                vec2(p.x, p.y + s),
                vec2(p.x - s, p.y),
                vec2(p.x + s, p.y),
                tint,
            );
        }
    }

    /// One cell per member: name and HP numbers on top, HP bar below.
    /// Narrow cells (many members) drop the numbers, then shorten the name.
    /// A small arrow next to the soul: where the controlled member shoots.
    fn draw_aim(&self, color: Color) {
        let (p, d) = (self.sim.soul, self.sim.aim);
        let side = vec2(-d.y, d.x);
        let tip = p + d * 19.0;
        let base = p + d * 12.0;
        draw_triangle(tip, base + side * 4.0, base - side * 4.0, color);
    }

    fn draw_party(&self) {
        let p = &self.painter;
        for (i, f) in self.sim.fighters.iter().enumerate() {
            let r = self.sim.panel_cell(i);
            let cell = Rect::new(r.x + 2.0, r.y, r.w - 4.0, r.h);
            draw_panel(cell);
            if i == self.sim.current && !self.sim.is_over() {
                draw_rectangle_lines(cell.x, cell.y, cell.w, cell.h, 3.0, YELLOW);
            }
            let color = if f.is_down() { DIM } else { WHITE };
            let (tr, tg, tb) = f.tint;
            let tint = Color::from_rgba(tr, tg, tb, 255);
            draw_rectangle(cell.x + 6.0, cell.y + 6.0, 6.0, 6.0, tint);

            let inner = cell.w - 2.0 * PAD;
            let hp = format!("{}/{}", f.hp.max(0), f.max_hp);
            let (name_w, hp_w) = (p.width(&f.name), p.width(&hp));
            let y = p.baseline(cell.y, 0);
            if name_w + hp_w + 8.0 <= inner {
                p.text(&hp, cell.x + cell.w - PAD - hp_w, y, color);
            }
            let name = if name_w <= inner {
                f.name.clone()
            } else {
                f.name.chars().take(1).collect()
            };
            p.text(&name, cell.x + PAD, y, color);
            let bar = Rect::new(cell.x + 6.0, cell.y + cell.h - 14.0, cell.w - 12.0, 6.0);
            hp_bar(
                bar,
                f.hp,
                f.max_hp.max(1),
                Color::from_rgba(90, 210, 110, 255),
            );
        }
    }

    fn draw_result(&self, texts: &Texts, config: &GameConfig) {
        let p = &self.painter;
        let mut lines = Vec::new();
        if self.sim.phase == Phase::Won {
            lines.push(texts.ui("battle_win"));
            let (exp, money) = self.rewards;
            lines.push(format!("+{exp} EXP"));
            if money > 0 {
                lines.push(format!("+{}", texts.money(money, config)));
            }
        } else {
            lines.push(texts.ui("battle_lose"));
        }
        let lines: Vec<(String, Color)> = lines
            .into_iter()
            .enumerate()
            .map(|(i, l)| (l, if i == 0 { YELLOW } else { WHITE }))
            .collect();
        draw_message_box(p, &lines);
    }
}

/// A panel sized to its lines, centred on the arena.
fn draw_message_box(p: &Painter, lines: &[(String, Color)]) {
    let w = lines.iter().map(|(l, _)| p.width(l)).fold(160.0, f32::max) + 2.0 * PAD;
    let h = p.list_height(lines.len());
    let r = Rect::new(
        ((VIRTUAL_WIDTH as f32 - w) / 2.0).round(),
        (ARENA.y + (ARENA.h - h) / 2.0).round(),
        w,
        h,
    );
    draw_panel(r);
    for (i, (l, color)) in lines.iter().enumerate() {
        p.text(l, r.x + PAD, p.baseline(r.y, i), *color);
    }
}

/// `[Haydut, Haydut, Kurt]` → `Haydut x2, Kurt`, in order of first appearance. Plain `x`:
/// every font has it.
fn group_names(names: &[&str]) -> String {
    let mut groups: Vec<(&str, usize)> = Vec::new();
    for &n in names {
        match groups.iter_mut().find(|(g, _)| *g == n) {
            Some((_, count)) => *count += 1,
            None => groups.push((n, 1)),
        }
    }
    groups
        .iter()
        .map(|&(n, c)| {
            if c > 1 {
                format!("{n} x{c}")
            } else {
                n.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn hp_bar(r: Rect, hp: i32, max: i32, color: Color) {
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.2, 0.2, 0.2, 1.0));
    let k = (hp.max(0) as f32 / max as f32).min(1.0);
    draw_rectangle(r.x, r.y, (r.w * k).round(), r.h, color);
}

#[cfg(test)]
mod tests {
    use super::group_names;

    #[test]
    fn same_names_are_grouped() {
        assert_eq!(
            group_names(&["Haydut", "Kurt", "Haydut"]),
            "Haydut x2, Kurt"
        );
        assert_eq!(group_names(&["Kurt"]), "Kurt");
    }
}
