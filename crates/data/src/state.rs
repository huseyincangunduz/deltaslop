//! Global game state (DESIGN.md §3): the only thing scripts can read and
//! write. M3 keeps it in memory; M4 adds saving and loading.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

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

/// Per-character state. Stats (hp, level...) arrive with M4.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberState {
    pub emotion: String,
    pub outfit: String,
}

impl Default for MemberState {
    fn default() -> Self {
        Self {
            emotion: "neutral".to_string(),
            outfit: "default".to_string(),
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
}

impl GameState {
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
    fn nil_is_falsy_and_prints_empty() {
        assert!(!Value::Nil.truthy());
        assert_eq!(Value::Nil.to_string(), "");
        assert!(Value::Str("x".into()).truthy());
    }
}
