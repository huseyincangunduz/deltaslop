//! The active language's texts (DESIGN.md §7): UI words, character, item,
//! room and currency names, and the table the interpreter uses for lines.
//!
//! Lookup order for a key: the active language's table, then the source
//! language's table, then a built-in default (UI words) or a name derived
//! from the id.

use std::collections::HashMap;
use std::path::Path;

use data::lang::load_table;
use data::{split_money, CharacterDef, GameConfig};

use crate::ui::{builtin_ui_text, display_name};

pub struct Texts {
    pub locale: String,
    pub source: String,
    table: HashMap<String, String>,
    /// Empty when the active language is the source language.
    source_table: HashMap<String, String>,
    /// Character id → `name_key` from its file.
    name_keys: HashMap<String, String>,
}

impl Texts {
    pub fn load(game_dir: &Path, config: &GameConfig, locale: &str) -> Self {
        let source = config.source_lang.clone();
        let table = load_table(game_dir, locale);
        let source_table = if locale == source {
            HashMap::new()
        } else {
            load_table(game_dir, &source)
        };
        let name_keys = CharacterDef::load_all(game_dir)
            .into_iter()
            .map(|d| (d.id, d.name_key))
            .collect();
        log::info!("dil / language: {locale} ({} metin / texts)", table.len());
        Self {
            locale: locale.to_string(),
            source,
            table,
            source_table,
            name_keys,
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.table
            .get(key)
            .or_else(|| self.source_table.get(key))
            .map(String::as_str)
    }

    /// An engine UI word (`save`, `items`...).
    pub fn ui(&self, key: &str) -> String {
        self.get(key).map_or_else(
            || builtin_ui_text(&self.locale, key).to_string(),
            String::from,
        )
    }

    fn name(&self, key: &str, id: &str) -> String {
        self.get(key).map_or_else(|| display_name(id), String::from)
    }

    pub fn character(&self, id: &str) -> String {
        let key = self
            .name_keys
            .get(id)
            .cloned()
            .unwrap_or_else(|| format!("char_{id}"));
        self.name(&key, id)
    }

    /// An enemy's name from its `name_key`, or its id.
    pub fn enemy(&self, def: &data::EnemyDef) -> String {
        self.name(&def.name_key, &def.id)
    }

    pub fn item(&self, id: &str) -> String {
        self.name(&format!("item_{id}"), id)
    }

    pub fn room(&self, id: &str) -> String {
        self.name(&format!("room_{id}"), id)
    }

    /// A language's own name (`lang_name` in its `ui.ron`), e.g. "English".
    pub fn language_name(game_dir: &Path, locale: &str) -> String {
        load_table(game_dir, locale)
            .remove("lang_name")
            .unwrap_or_else(|| locale.to_string())
    }
    pub fn money(&self, wallet: u64, config: &GameConfig) -> String {
        self.money_join(wallet, config, " ")
    }

    /// `1234` → `12 altın 3 gümüş 4 bakır`, names from `currency_<id>`.
    pub fn money_join(&self, wallet: u64, config: &GameConfig, join_char: &str) -> String {
        let mut join_char_mut = join_char;
        if join_char_mut.is_empty() {
            join_char_mut = " ";
        }
        let parts = split_money(wallet, &config.currency);
        if parts.is_empty() {
            return wallet.to_string();
        }
        parts
            .iter()
            .map(|(id, n)| {
                let name = self.get(&format!("currency_{id}")).unwrap_or(id);
                format!("{n} {name}")
            })
            .collect::<Vec<_>>()
            .join(join_char_mut)
    }

    /// Formats an amount like the menu does (`1234` → `123 altın 4 gümüş`),
    /// for the scripts' `{var:x|money}` pipe. It copies what it needs, so
    /// it does not borrow `self` and can live inside the interpreter;
    /// `move` hands those copies to the closure.
    pub fn money_formatter(&self, config: &GameConfig) -> impl Fn(u64) -> String + 'static {
        let units = config.currency.clone();
        let names: HashMap<String, String> = units
            .iter()
            .map(|c| {
                let name = self.get(&format!("currency_{}", c.id)).unwrap_or(&c.id);
                (c.id.clone(), name.to_string())
            })
            .collect();
        move |amount| {
            let parts = split_money(amount, &units);
            if parts.is_empty() {
                return amount.to_string();
            }
            parts
                .iter()
                .map(|(id, n)| format!("{n} {}", names.get(id).unwrap_or(id)))
                .collect::<Vec<_>>()
                .join(" ")
        }
    }

    /// Table for the interpreter: `None` in the source language, where
    /// scripts are shown as written.
    pub fn script_table(&self) -> Option<HashMap<String, String>> {
        (self.locale != self.source).then(|| self.table.clone())
    }

    /// Preferred languages for localized images: active, then source.
    pub fn asset_locales(&self) -> Vec<String> {
        let mut v = vec![self.locale.clone()];
        if self.source != self.locale {
            v.push(self.source.clone());
        }
        v
    }
}
