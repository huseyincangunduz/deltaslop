//! `.story` scripting language: lexer, parser, AST and interpreter.
//!
//! This crate must not depend on macroquad: the interpreter produces
//! commands, the engine executes them (DESIGN.md §2.2, §6).

pub mod ast;
pub mod error;
pub mod eval;
pub mod lexer;
pub mod parser;
pub mod vm;

pub use ast::Program;
pub use error::ScriptError;
pub use eval::ObjectRef;
pub use parser::{parse_expr, parse_file, parse_files};
pub use vm::{BattleOutcome, Command, MenuChoice, Reply, Request, ThreadId, Vm};
