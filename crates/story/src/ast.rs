//! Syntax tree of a story program.
//!
//! All blocks of all files live in one arena (`Program::blocks`) and refer
//! to each other by index (`BlockId`). Plain indices instead of references
//! avoid lifetimes, and let the interpreter store "where am I" as numbers it
//! can keep between frames.

use std::collections::HashMap;

use data::{Dir, Value};

pub type BlockId = usize;
pub type Block = Vec<Stmt>;

/// Where something is in the source. `file` indexes `Program::files`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pos {
    pub file: usize,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BinOp {
    Or,
    And,
    Eq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnOp {
    Not,
    Neg,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Lit(Value),
    /// `flags.x`, `party.kel.hp`, `money`...
    Path(Vec<String>, Pos),
    /// `has_item("x")`, `item.count("x")`.
    Call(Vec<String>, Vec<Expr>, Pos),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowKind {
    /// Fullbody inside `novel:`, portrait elsewhere.
    Auto,
    Portrait,
    Fullbody,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MoveTarget {
    Tile(i32, i32),
    Steps(Dir, u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub text: String,
    pub line_id: Option<String>,
    /// Where the choice text is (for `lang-extract`).
    pub pos: Pos,
    pub block: BlockId,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    // Flow
    Jump(String),
    Call(String),
    Return,
    End,
    If {
        branches: Vec<(Expr, BlockId)>,
        else_block: Option<BlockId>,
    },
    Menu(Vec<Choice>),
    Wait(f32),
    // Variables
    Set {
        target: Vec<String>,
        value: Expr,
    },
    Emotion {
        who: String,
        emotion: String,
    },
    // Dialogue
    Say {
        speaker: String,
        text: String,
        line_id: Option<String>,
    },
    /// `emotion` is empty when not written: use the character's current one.
    Show {
        who: String,
        kind: ShowKind,
        emotion: String,
    },
    Hide(String),
    Novel(BlockId),
    Bg(String),
    // World
    Teleport {
        room: String,
        spawn: String,
    },
    Move {
        who: String,
        target: MoveTarget,
    },
    Face {
        who: String,
        dir: Dir,
    },
    Camera(Vec<String>),
    Fade {
        out: bool,
        secs: f32,
    },
    LockInput(bool),
    // Party
    Join(String),
    Leave(String),
    Leader(String),
    Outfit {
        who: String,
        outfit: String,
    },
    Heal(String),
    // Items / money
    GiveItem {
        id: String,
        count: u32,
    },
    TakeItem {
        id: String,
        count: u32,
    },
    /// `give money <n> [unit]`: `unit: None` = the smallest unit.
    GiveMoney {
        amount: u64,
        unit: Option<String>,
    },
    TakeMoney {
        amount: u64,
        unit: Option<String>,
    },
    GiveExp {
        amount: u64,
        who: Option<String>,
    },
    // Ambient channel
    Ambient {
        start: bool,
        label: String,
    },
    // Saving
    SavePoint,
    SaveMode(String),
    Autosave,
    // Audio
    Music(String),
    Sfx(String),
    StopMusic(Option<f32>),
    // Battle
    Battle {
        encounter: String,
        music: Option<String>,
        on_win: Option<BlockId>,
        on_lose: Option<BlockId>,
    },
    // Game
    GameOver,
    Credits,
    Emit(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub pos: Pos,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub block: BlockId,
    pub pos: Pos,
}

/// `on <event> [arg]:` in `_hooks.story` (DESIGN.md §6.5).
#[derive(Debug, Clone, PartialEq)]
pub struct Hook {
    pub event: String,
    pub arg: Option<String>,
    pub block: BlockId,
    pub pos: Pos,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    /// Source file names, for error messages.
    pub files: Vec<String>,
    pub blocks: Vec<Block>,
    pub labels: HashMap<String, Label>,
    pub hooks: Vec<Hook>,
}

impl Program {
    /// `file:line:col` of a position.
    pub fn locate(&self, pos: Pos) -> String {
        format!(
            "{}:{}:{}",
            self.files.get(pos.file).map_or("?", String::as_str),
            pos.line,
            pos.col
        )
    }

    pub fn file_name(&self, pos: Pos) -> &str {
        self.files.get(pos.file).map_or("?", String::as_str)
    }
}
