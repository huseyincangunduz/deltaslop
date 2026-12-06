//! Global game state (DESIGN.md §3): the only thing scripts can read and
//! write, and everything a save file holds (see `save.rs`).
//!
//! Every field here is part of the save format: adding, removing or
//! reordering one changes what postcard writes, so it needs a new
//! `save::SAVE_FORMAT` and a migration (DESIGN.md §8).

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::{CharacterDef, Dir, GameConfig};

/// A script value. `Nil` is what an unset variable reads as: it behaves as
/// `false`, `0` and `""`, so new variables never break old saves.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum Value {
    #[default]
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
}

impl Value {
    pub fn truthy(&self) -> bool {
        match self {
            Value::Nil => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
        }
    }

    /// Name of the type, for error messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Str(_) => "string",
        }
    }
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Nil => Ok(()),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Float(x) => write!(f, "{x}"),
            Value::Str(s) => f.write_str(s),
        }
    }
}

/// Per-character state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberState {
    pub emotion: String,
    pub outfit: String,
    /// A member with `hp < 1` is down (DESIGN.md §3).
    pub hp: i32,
    pub max_hp: i32,
    pub mp: i32,
    pub max_mp: i32,
    pub level: u32,
    pub exp: u64,
}

impl MemberState {
    /// Starting state from the character file: full HP/MP, level 1.
    pub fn from_def(def: &CharacterDef) -> Self {
        Self {
            emotion: "neutral".to_string(),
            outfit: def.outfit.clone(),
            hp: def.max_hp,
            max_hp: def.max_hp,
            mp: def.max_mp,
            max_mp: def.max_mp,
            level: 1,
            exp: 0,
        }
    }

    pub fn is_down(&self) -> bool {
        self.hp < 1
    }
}

impl Default for MemberState {
    fn default() -> Self {
        Self::from_def(&CharacterDef::default())
    }
}

/// When the player may save (DESIGN.md §8). In `game.ron` and scripts it is
/// written `anywhere`, `points_only` or `disabled`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavePolicy {
    /// From the menu at any time (unless the room has `save_allowed: false`).
    #[default]
    Anywhere,
    /// Only at `save_point` objects.
    PointsOnly,
    /// Not at all.
    Disabled,
}

impl SavePolicy {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "anywhere" => Some(Self::Anywhere),
            "points_only" => Some(Self::PointsOnly),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GameState {
    /// In order; `party[0]` is the leader.
    pub party: Vec<String>,
    /// Every character the game has touched, in the party or not.
    pub members: HashMap<String, MemberState>,
    /// Money in the smallest currency unit.
    pub wallet: u64,
    /// item id → count. A `BTreeMap` keeps a stable order for menus and saves.
    pub inventory: BTreeMap<String, u32>,
    /// Free-form script variables (`flags.x`).
    pub flags: HashMap<String, Value>,
    /// room id → object id → field → value (`room.x` in scripts).
    pub room_state: HashMap<String, HashMap<String, HashMap<String, Value>>>,
    /// Active locale, e.g. `tr-tr`.
    pub lang: String,
    /// Room the party is in.
    pub current_room: String,
    /// Tile the leader stands on, and where they look.
    pub player_tile: (i32, i32),
    pub facing: Dir,
    pub save_policy: SavePolicy,
    /// Seconds played, menus included.
    pub play_time: f64,
    /// Music playing (`music <id>` or the room's `music`); `None` = silence.
    /// Added in save format 2.
    pub music: Option<String>,
}

impl GameState {
    /// State at the start of a new game. `characters` are the game's
    /// character files; members without a file get default stats when they
    /// are first used.
    pub fn new_game(config: &GameConfig, characters: &[CharacterDef]) -> Self {
        let party = if config.party.is_empty() {
            log::warn!("game.ron: 'party' boş / party is empty, using a placeholder");
            vec!["player".to_string()]
        } else {
            config.party.clone()
        };
        Self {
            party,
            members: characters
                .iter()
                .map(|def| (def.id.clone(), MemberState::from_def(def)))
                .collect(),
            lang: config.source_lang.clone(),
            current_room: config.start_room.clone(),
            save_policy: config.save_mode,
            ..Default::default()
        }
    }

    pub fn leader(&self) -> Option<&str> {
        self.party.first().map(String::as_str)
    }

    /// The member's state, created with defaults on first use.
    pub fn member_mut(&mut self, id: &str) -> &mut MemberState {
        self.members.entry(id.to_string()).or_default()
    }

    /// Moves `id` to the front; the others keep their order.
    /// Returns false if `id` is not in the party.
    pub fn set_leader(&mut self, id: &str) -> bool {
        match self.party.iter().position(|m| m == id) {
            Some(i) => {
                let m = self.party.remove(i);
                self.party.insert(0, m);
                true
            }
            None => false,
        }
    }

    /// Adds `id` to the end of the party. Returns false if already in it.
    /// The member's state is created by whoever knows the character's
    /// starting outfit (the engine), not here.
    pub fn join(&mut self, id: &str) -> bool {
        if self.party.iter().any(|m| m == id) {
            return false;
        }
        self.party.push(id.to_string());
        true
    }

    /// Removes `id` from the party. Returns false if not in it.
    pub fn leave(&mut self, id: &str) -> bool {
        let before = self.party.len();
        self.party.retain(|m| m != id);
        self.party.len() != before
    }

    pub fn item_count(&self, id: &str) -> u32 {
        self.inventory.get(id).copied().unwrap_or(0)
    }

    pub fn give_item(&mut self, id: &str, count: u32) {
        *self.inventory.entry(id.to_string()).or_insert(0) += count;
    }

    /// Removes up to `count`; returns how many were actually removed.
    pub fn take_item(&mut self, id: &str, count: u32) -> u32 {
        let have = self.item_count(id);
        let taken = have.min(count);
        if have - taken == 0 {
            self.inventory.remove(id);
        } else {
            self.inventory.insert(id.to_string(), have - taken);
        }
        taken
    }

    /// Removes up to `amount`; returns how much was actually removed.
    pub fn take_money(&mut self, amount: u64) -> u64 {
        let taken = self.wallet.min(amount);
        self.wallet -= taken;
        taken
    }

    /// Full HP and MP for one member (a down member gets up too).
    /// Returns false if the character is unknown.
    pub fn heal(&mut self, id: &str) -> bool {
        match self.members.get_mut(id) {
            Some(m) => {
                m.hp = m.max_hp;
                m.mp = m.max_mp;
                true
            }
            None => false,
        }
    }

    /// `heal party`: every party member.
    pub fn heal_party(&mut self) {
        for id in self.party.clone() {
            self.member_mut(&id);
            self.heal(&id);
        }
    }

    /// `give exp <n> [who]` (DESIGN.md §3). With `who`, only that member
    /// gets it. Without, it is split evenly between party members who are
    /// not down; the remainder goes one point each in party order.
    /// Returns who received how much (empty if nobody could).
    pub fn give_exp(&mut self, amount: u64, who: Option<&str>) -> Vec<(String, u64)> {
        let receivers: Vec<String> = match who {
            Some(id) => vec![id.to_string()],
            None => self
                .party
                .iter()
                .filter(|id| self.members.get(*id).is_none_or(|m| !m.is_down()))
                .cloned()
                .collect(),
        };
        if receivers.is_empty() {
            return Vec::new();
        }
        let n = receivers.len() as u64;
        let (share, rest) = (amount / n, amount % n);
        receivers
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                let got = share + u64::from((i as u64) < rest);
                let m = self.member_mut(&id);
                m.exp = m.exp.saturating_add(got);
                (id, got)
            })
            .collect()
    }

    /// Battle EXP (DESIGN.md §3): `fighters` are the members who fought,
    /// with the damage each took. Members who are down get nothing. A
    /// `weight` share of `total` follows damage taken, the rest is split
    /// evenly; if nobody took damage, all of it is split evenly. Points
    /// left over from rounding go to whoever took the most damage.
    pub fn give_battle_exp(
        &mut self,
        total: u64,
        fighters: &[(String, u64)],
        weight: f32,
    ) -> Vec<(String, u64)> {
        let up: Vec<&(String, u64)> = fighters
            .iter()
            .filter(|(id, _)| self.members.get(id).is_none_or(|m| !m.is_down()))
            .collect();
        if up.is_empty() {
            return Vec::new();
        }
        let damage_sum: u64 = up.iter().map(|(_, d)| d).sum();
        let weighted = if damage_sum == 0 {
            0
        } else {
            (total as f64 * f64::from(weight.clamp(0.0, 1.0))).floor() as u64
        };
        let even = (total - weighted) / up.len() as u64;
        let mut got: Vec<(String, u64)> = up
            .iter()
            .map(|(id, d)| {
                // u128: `weighted * d` may not fit in u64.
                let share = (u128::from(weighted) * u128::from(*d))
                    .checked_div(u128::from(damage_sum))
                    .unwrap_or(0) as u64;
                (id.clone(), even + share)
            })
            .collect();
        let rest = total - got.iter().map(|(_, n)| n).sum::<u64>();
        // `max_by_key` keeps the last of equal maxima; reversing makes the
        // earliest member win ties.
        if let Some(i) = (0..up.len()).rev().max_by_key(|&i| up[i].1) {
            got[i].1 += rest;
        }
        for (id, n) in &got {
            let m = self.member_mut(id);
            m.exp = m.exp.saturating_add(*n);
        }
        got
    }

    pub fn room_value(&self, room: &str, object: &str, field: &str) -> Value {
        self.room_state
            .get(room)
            .and_then(|r| r.get(object))
            .and_then(|o| o.get(field))
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_room_value(&mut self, room: &str, object: &str, field: &str, value: Value) {
        self.room_state
            .entry(room.to_string())
            .or_default()
            .entry(object.to_string())
            .or_default()
            .insert(field.to_string(), value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn party(ids: &[&str]) -> GameState {
        let mut s = GameState::default();
        for id in ids {
            s.join(id);
        }
        s
    }

    #[test]
    fn party_changes() {
        let mut s = party(&["a", "b", "c"]);
        assert!(!s.join("a"));
        assert!(s.set_leader("c"));
        assert_eq!(s.party, ["c", "a", "b"]);
        assert!(!s.set_leader("x"));
        assert!(s.leave("a"));
        assert_eq!(s.party, ["c", "b"]);
        assert_eq!(s.leader(), Some("c"));
    }

    #[test]
    fn items_and_money_never_go_negative() {
        let mut s = GameState::default();
        s.give_item("elma", 2);
        assert_eq!(s.take_item("elma", 5), 2);
        assert_eq!(s.item_count("elma"), 0);
        assert!(s.inventory.is_empty());
        s.wallet = 10;
        assert_eq!(s.take_money(25), 10);
        assert_eq!(s.wallet, 0);
    }

    #[test]
    fn room_values_default_to_nil() {
        let mut s = GameState::default();
        assert_eq!(s.room_value("ev", "kanepe", "picked"), Value::Nil);
        s.set_room_value("ev", "kanepe", "picked", Value::Bool(true));
        assert_eq!(s.room_value("ev", "kanepe", "picked"), Value::Bool(true));
    }

    #[test]
    fn heal_restores_hp_and_mp() {
        let mut s = party(&["a", "b"]);
        s.member_mut("a").hp = 0;
        s.member_mut("b").mp = 1;
        s.heal_party();
        assert_eq!(s.members["a"].hp, s.members["a"].max_hp);
        assert_eq!(s.members["b"].mp, s.members["b"].max_mp);
        assert!(!s.heal("nobody"));
    }

    #[test]
    fn exp_is_split_between_members_not_down() {
        let mut s = party(&["a", "b", "c"]);
        s.member_mut("c").hp = 0;
        let got = s.give_exp(11, None);
        assert_eq!(got, [("a".to_string(), 6), ("b".to_string(), 5)]);
        assert_eq!(s.members["c"].exp, 0);
        // A named member gets everything, even when down.
        s.give_exp(4, Some("c"));
        assert_eq!(s.members["c"].exp, 4);
        // Nobody standing: nothing given.
        for id in ["a", "b"] {
            s.member_mut(id).hp = 0;
        }
        assert!(s.give_exp(10, None).is_empty());
    }

    #[test]
    fn battle_exp_follows_damage_taken() {
        let mut s = party(&["a", "b", "c", "d"]);
        s.member_mut("d").hp = 0;
        let fighters = |v: &[(&str, u64)]| -> Vec<(String, u64)> {
            v.iter().map(|(id, d)| (id.to_string(), *d)).collect()
        };
        // 50 by damage (a 37, b 12), 50 evenly (16 each), 3 left → a.
        // `d` is down: no EXP, and its damage does not count.
        let got = s.give_battle_exp(
            100,
            &fighters(&[("a", 30), ("b", 10), ("c", 0), ("d", 99)]),
            0.5,
        );
        let want = fighters(&[("a", 56), ("b", 28), ("c", 16)]);
        assert_eq!(got, want);
        assert_eq!(s.members["a"].exp, 56);
        assert_eq!(s.members["d"].exp, 0);
        // Nobody hurt: all even, the rest to the first.
        let mut s = party(&["a", "b", "c"]);
        let got = s.give_battle_exp(10, &fighters(&[("a", 0), ("b", 0), ("c", 0)]), 0.5);
        assert_eq!(got, fighters(&[("a", 4), ("b", 3), ("c", 3)]));
        // Weight 1: all by damage.
        let got = s.give_battle_exp(9, &fighters(&[("a", 1), ("b", 2)]), 1.0);
        assert_eq!(got, fighters(&[("a", 3), ("b", 6)]));
    }

    #[test]
    fn new_game_uses_config_and_character_files() {
        let config = GameConfig {
            party: vec!["ada".into()],
            start_room: "bahce".into(),
            save_mode: SavePolicy::PointsOnly,
            ..Default::default()
        };
        let ada = CharacterDef {
            id: "ada".into(),
            outfit: "pajama".into(),
            max_hp: 33,
            ..Default::default()
        };
        let s = GameState::new_game(&config, &[ada]);
        assert_eq!(s.leader(), Some("ada"));
        assert_eq!(s.current_room, "bahce");
        assert_eq!(s.save_policy, SavePolicy::PointsOnly);
        let m = &s.members["ada"];
        assert_eq!((m.hp, m.max_hp, m.level), (33, 33, 1));
        assert_eq!(m.outfit, "pajama");
    }

    #[test]
    fn save_policy_names() {
        assert_eq!(
            SavePolicy::parse("points_only"),
            Some(SavePolicy::PointsOnly)
        );
        assert_eq!(SavePolicy::parse("never"), None);
    }

    #[test]
    fn nil_is_falsy_and_prints_empty() {
        assert!(!Value::Nil.truthy());
        assert_eq!(Value::Nil.to_string(), "");
        assert!(Value::Str("x".into()).truthy());
    }
}
