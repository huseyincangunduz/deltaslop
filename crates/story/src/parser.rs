//! Builds a [`Program`] from lexed lines.
//!
//! Grammar, informally:
//! ```text
//! file      := (label | hook)*
//! label     := "label" NAME ":" block
//! hook      := "on" EVENT [ARG] ":" block
//! block     := statements indented one level deeper than their header
//! ```
//! Each statement is one line; see `parse_stmt` for the list.

use data::{Dir, Value};

use crate::ast::*;
use crate::error::ScriptError;
use crate::lexer::{lex, Line, Tok, Token};

/// Parses several files into one program.
///
/// A file with an error contributes nothing (its labels are not added), but
/// other files still load. Returns every error found, plus warnings such as
/// jumps to unknown labels.
pub fn parse_files(files: &[(String, String)]) -> (Program, Vec<ScriptError>) {
    let mut program = Program::default();
    let mut errors = Vec::new();
    for (name, src) in files {
        if let Err(e) = parse_file(&mut program, name, src) {
            errors.push(e);
        }
    }
    errors.extend(validate(&program));
    (program, errors)
}

/// Parses one file into `program`. On error, `program` is left unchanged.
pub fn parse_file(program: &mut Program, name: &str, src: &str) -> Result<(), ScriptError> {
    let lines = lex(name, src)?;
    let file = program.files.len();
    program.files.push(name.to_string());
    let blocks_before = program.blocks.len();

    let mut p = Parser {
        lines: &lines,
        pos: 0,
        file,
        file_name: name,
        blocks: &mut program.blocks,
    };
    let result = p.parse_top();
    let (labels, hooks) = match result {
        Ok(v) => v,
        Err(e) => {
            program.blocks.truncate(blocks_before);
            return Err(e);
        }
    };

    for (name_, label) in &labels {
        if let Some(prev) = program.labels.get(name_) {
            let e = ScriptError::new(
                name,
                label.pos.line,
                label.pos.col,
                format!(
                    "label '{name_}' zaten {} içinde tanımlı / label already defined there",
                    program.locate(prev.pos)
                ),
            );
            program.blocks.truncate(blocks_before);
            return Err(e);
        }
    }
    program.labels.extend(labels);
    program.hooks.extend(hooks);
    Ok(())
}

/// Parses a standalone expression, e.g. a Tiled `condition` property.
pub fn parse_expr(file: &str, src: &str) -> Result<Expr, ScriptError> {
    let lines = lex(file, src)?;
    let Some(line) = lines.first() else {
        return Err(ScriptError::new(file, 1, 1, "boş ifade / empty expression"));
    };
    if lines.len() > 1 {
        return Err(ScriptError::new(
            file,
            lines[1].line,
            1,
            "ifade tek satır olmalı / expression must be one line",
        ));
    }
    let mut c = Cursor {
        line,
        i: 0,
        file: 0,
        file_name: file,
    };
    let e = c.expr()?;
    c.end()?;
    Ok(e)
}

/// Reports jumps, calls and ambient starts that name unknown labels.
pub fn validate(program: &Program) -> Vec<ScriptError> {
    let mut out = Vec::new();
    for block in &program.blocks {
        for stmt in block {
            let target = match &stmt.kind {
                StmtKind::Jump(l) | StmtKind::Call(l) => Some(l),
                StmtKind::Ambient { label, .. } => Some(label),
                _ => None,
            };
            if let Some(label) = target {
                if !program.labels.contains_key(label) {
                    out.push(ScriptError::new(
                        program.file_name(stmt.pos),
                        stmt.pos.line,
                        stmt.pos.col,
                        format!("tanımsız label '{label}' / unknown label"),
                    ));
                }
            }
        }
    }
    out
}

/// Words that start a command; they cannot be used as speaker names.
pub const KEYWORDS: &[&str] = &[
    "label",
    "on",
    "jump",
    "call",
    "return",
    "end",
    "if",
    "elif",
    "else",
    "menu",
    "wait",
    "set",
    "emotion",
    "show",
    "hide",
    "novel",
    "bg",
    "teleport",
    "move",
    "face",
    "camera",
    "fade",
    "lock_input",
    "unlock_input",
    "join",
    "leave",
    "leader",
    "outfit",
    "heal",
    "give",
    "take",
    "ambient",
    "save_point",
    "save_mode",
    "autosave",
    "music",
    "sfx",
    "stop",
    "battle",
    "game_over",
    "credits",
    "emit",
];

struct Parser<'a> {
    lines: &'a [Line],
    pos: usize,
    file: usize,
    file_name: &'a str,
    blocks: &'a mut Vec<Block>,
}

type Labels = Vec<(String, Label)>;

impl Parser<'_> {
    fn cursor<'l>(&self, line: &'l Line) -> Cursor<'l>
    where
        Self: 'l,
    {
        Cursor {
            line,
            i: 0,
            file: self.file,
            file_name: self.file_name,
        }
    }

    fn err(&self, line: usize, col: usize, msg: impl Into<String>) -> ScriptError {
        ScriptError::new(self.file_name, line, col, msg)
    }

    fn parse_top(&mut self) -> Result<(Labels, Vec<Hook>), ScriptError> {
        let mut labels: Labels = Vec::new();
        let mut hooks = Vec::new();
        while self.pos < self.lines.len() {
            let line = &self.lines[self.pos];
            if line.indent != 0 {
                return Err(self.err(line.line, 1, "beklenmeyen girinti / unexpected indentation"));
            }
            let mut c = self.cursor(line);
            let pos = c.pos();
            match c.ident("label")?.as_str() {
                "label" => {
                    let name = c.ident("label adı / label name")?;
                    c.colon()?;
                    c.end()?;
                    self.pos += 1;
                    if let Some((_, prev)) = labels.iter().find(|(n, _)| *n == name) {
                        return Err(self.err(
                            pos.line,
                            pos.col,
                            format!("label '{name}' bu dosyada {}. satırda zaten var / label already defined on line {}", prev.pos.line, prev.pos.line),
                        ));
                    }
                    let block = self.block(1, line)?;
                    labels.push((name, Label { block, pos }));
                }
                "on" => {
                    let event = c.ident("olay adı / event name")?;
                    let arg = if c.peek() == Some(&Tok::Colon) {
                        None
                    } else {
                        Some(c.name("olay argümanı / event argument")?)
                    };
                    c.colon()?;
                    c.end()?;
                    self.pos += 1;
                    let block = self.block(1, line)?;
                    hooks.push(Hook {
                        event,
                        arg,
                        block,
                        pos,
                    });
                }
                other => {
                    return Err(self.err(
                        pos.line,
                        pos.col,
                        format!("en üst seviyede yalnızca 'label' veya 'on' olabilir, '{other}' bulundu / only 'label' or 'on' allowed at top level"),
                    ))
                }
            }
        }
        Ok((labels, hooks))
    }

    /// Parses the block that must follow `header` at `indent`.
    fn block(&mut self, indent: usize, header: &Line) -> Result<BlockId, ScriptError> {
        match self.lines.get(self.pos) {
            Some(l) if l.indent == indent => {}
            Some(l) if l.indent > indent => {
                return Err(self.err(l.line, 1, "fazla girinti / too much indentation"))
            }
            _ => {
                return Err(self.err(
                    header.line,
                    header.end_col,
                    "':' sonrası girintili bir blok bekleniyordu / expected an indented block after ':'",
                ))
            }
        }
        let mut stmts = Vec::new();
        while let Some(l) = self.lines.get(self.pos) {
            if l.indent < indent {
                break;
            }
            if l.indent > indent {
                return Err(self.err(l.line, 1, "beklenmeyen girinti / unexpected indentation"));
            }
            stmts.push(self.stmt(indent)?);
        }
        self.blocks.push(stmts);
        Ok(self.blocks.len() - 1)
    }

    fn stmt(&mut self, indent: usize) -> Result<Stmt, ScriptError> {
        let line = &self.lines[self.pos];
        self.pos += 1;
        let mut c = self.cursor(line);
        let pos = c.pos();

        // `<speaker> "text"`. Command names are reserved, so `music "x"` is
        // the music command, not a character called "music" speaking.
        if let (Some(Tok::Ident(speaker)), Some(Tok::Str(text))) = (c.peek_at(0), c.peek_at(1)) {
            if !KEYWORDS.contains(&speaker.as_str()) {
                let (speaker, text) = (speaker.clone(), text.clone());
                c.i = 2;
                c.end()?;
                return Ok(Stmt {
                    kind: StmtKind::Say {
                        speaker,
                        text,
                        line_id: line.line_id.clone(),
                    },
                    pos,
                });
            }
        }

        let word = c.ident("komut / command")?;
        let kind = match word.as_str() {
            "jump" => StmtKind::Jump(c.name("label")?),
            "call" => StmtKind::Call(c.name("label")?),
            "return" => StmtKind::Return,
            "end" => StmtKind::End,
            "if" => return self.if_chain(c, indent, line, pos),
            "elif" | "else" => {
                return Err(self.err(pos.line, pos.col, format!("'{word}' öncesinde 'if' yok / '{word}' without 'if'")))
            }
            "menu" => {
                c.colon()?;
                c.end()?;
                return self.menu(indent, line, pos);
            }
            "wait" => StmtKind::Wait(c.number("saniye / seconds")?),
            "set" => {
                let target = c.path()?;
                if !matches!(target.first().map(String::as_str), Some("flags" | "room")) || target.len() != 2 {
                    return Err(self.err(
                        pos.line,
                        pos.col + 4,
                        "yalnızca flags.<ad> ve room.<ad> değiştirilebilir / only flags.<name> and room.<name> can be set",
                    ));
                }
                c.expect(Tok::Assign, "'='")?;
                StmtKind::Set {
                    target,
                    value: c.expr()?,
                }
            }
            "emotion" => StmtKind::Emotion {
                who: c.name("karakter / character")?,
                emotion: c.name("duygu / emotion")?,
            },
            "show" => {
                let who = c.name("karakter / character")?;
                let mut kind = ShowKind::Auto;
                // Empty = the character's current emotion (set with `emotion`).
                let mut emotion = String::new();
                if !c.at_end() {
                    let w = c.name("duygu / emotion")?;
                    match w.as_str() {
                        "portrait" => kind = ShowKind::Portrait,
                        "fullbody" => kind = ShowKind::Fullbody,
                        _ => emotion = w,
                    }
                    if kind != ShowKind::Auto && !c.at_end() {
                        emotion = c.name("duygu / emotion")?;
                    }
                }
                StmtKind::Show { who, kind, emotion }
            }
            "hide" => StmtKind::Hide(c.name("karakter / character")?),
            "novel" => {
                c.colon()?;
                c.end()?;
                let block = self.block(indent + 1, line)?;
                return Ok(Stmt {
                    kind: StmtKind::Novel(block),
                    pos,
                });
            }
            "bg" => StmtKind::Bg(c.name("arka plan / background")?),
            "teleport" => StmtKind::Teleport {
                room: c.name("oda / room")?,
                spawn: c.name("spawn")?,
            },
            "move" => {
                let who = c.name("obje / object")?;
                let target = if c.accept_ident("to") {
                    MoveTarget::Tile(c.int("x")? as i32, c.int("y")? as i32)
                } else {
                    let dir = c.dir()?;
                    let n = if c.at_end() { 1 } else { c.int("adım sayısı / step count")? };
                    MoveTarget::Steps(dir, n.max(0) as u32)
                };
                StmtKind::Move { who, target }
            }
            "face" => StmtKind::Face {
                who: c.name("obje / object")?,
                dir: c.dir()?,
            },
            "camera" => {
                let mut args = Vec::new();
                while !c.at_end() {
                    args.push(c.name("kamera argümanı / camera argument")?);
                }
                StmtKind::Camera(args)
            }
            "fade" => {
                let out = match c.ident("in/out")?.as_str() {
                    "in" => false,
                    "out" => true,
                    other => return Err(self.err(pos.line, pos.col + 5, format!("'in' veya 'out' bekleniyordu, '{other}' bulundu / expected 'in' or 'out'"))),
                };
                let secs = if c.at_end() { 0.5 } else { c.number("saniye / seconds")? };
                StmtKind::Fade { out, secs }
            }
            "lock_input" => StmtKind::LockInput(true),
            "unlock_input" => StmtKind::LockInput(false),
            "join" => StmtKind::Join(c.name("karakter / character")?),
            "leave" => StmtKind::Leave(c.name("karakter / character")?),
            "leader" => StmtKind::Leader(c.name("karakter / character")?),
            "outfit" => StmtKind::Outfit {
                who: c.name("karakter / character")?,
                outfit: c.name("kıyafet / outfit")?,
            },
            "heal" => StmtKind::Heal(c.name("karakter veya party / character or party")?),
            "give" | "take" => {
                let give = word == "give";
                match c.ident("item/money/exp")?.as_str() {
                    "item" => {
                        let id = c.name("eşya / item")?;
                        let count = if c.at_end() { 1 } else { c.int("adet / count")?.max(0) as u32 };
                        if give {
                            StmtKind::GiveItem { id, count }
                        } else {
                            StmtKind::TakeItem { id, count }
                        }
                    }
                    "money" => {
                        let amount = c.int("miktar / amount")?.max(0) as u64;
                        let unit = if c.at_end() { None } else { Some(c.name("para birimi / currency")?) };
                        if give {
                            StmtKind::GiveMoney { amount, unit }
                        } else {
                            StmtKind::TakeMoney { amount, unit }
                        }
                    }
                    "exp" if give => {
                        let amount = c.int("miktar / amount")?.max(0) as u64;
                        let who = if c.at_end() { None } else { Some(c.name("karakter / character")?) };
                        StmtKind::GiveExp { amount, who }
                    }
                    other => {
                        return Err(self.err(pos.line, pos.col, format!("'{word} {other}' bilinmiyor; item, money{} bekleniyordu / unknown, expected item, money{}", if give { " veya exp" } else { "" }, if give { " or exp" } else { "" })))
                    }
                }
            }
            "ambient" => {
                let start = match c.ident("start/stop")?.as_str() {
                    "start" => true,
                    "stop" => false,
                    other => return Err(self.err(pos.line, pos.col, format!("'ambient start' veya 'ambient stop' bekleniyordu, '{other}' bulundu / expected start or stop"))),
                };
                StmtKind::Ambient {
                    start,
                    label: c.name("label")?,
                }
            }
            "save_point" => StmtKind::SavePoint,
            "save_mode" => {
                let mode = c.name("anywhere/points_only/disabled")?;
                if !matches!(mode.as_str(), "anywhere" | "points_only" | "disabled") {
                    return Err(self.err(pos.line, pos.col, format!("bilinmeyen kayıt modu '{mode}' (anywhere, points_only, disabled) / unknown save mode")));
                }
                StmtKind::SaveMode(mode)
            }
            "autosave" => StmtKind::Autosave,
            "music" => StmtKind::Music(c.name("müzik / music")?),
            "sfx" => StmtKind::Sfx(c.name("ses efekti / sound effect")?),
            "stop" => {
                c.expect_ident("music")?;
                let fade = if c.at_end() { None } else { Some(c.number("saniye / seconds")?) };
                StmtKind::StopMusic(fade)
            }
            "battle" => return self.battle(c, indent, line, pos),
            "game_over" => StmtKind::GameOver,
            "credits" => StmtKind::Credits,
            "emit" => StmtKind::Emit(c.name("olay / event")?),
            "label" | "on" => {
                return Err(self.err(pos.line, pos.col, format!("'{word}' yalnızca en üst seviyede olabilir / '{word}' only allowed at top level")))
            }
            other => {
                let hint = if c.peek().is_none() {
                    " (konuşma için: kim \"metin\" / to speak: who \"text\")"
                } else {
                    ""
                };
                return Err(self.err(pos.line, pos.col, format!("bilinmeyen komut '{other}'{hint} / unknown command")));
            }
        };
        c.end()?;
        Ok(Stmt { kind, pos })
    }

    fn if_chain(
        &mut self,
        mut c: Cursor,
        indent: usize,
        line: &Line,
        pos: Pos,
    ) -> Result<Stmt, ScriptError> {
        let cond = c.expr()?;
        c.colon()?;
        c.end()?;
        let mut branches = vec![(cond, self.block(indent + 1, line)?)];
        let mut else_block = None;

        while let Some(next) = self.lines.get(self.pos) {
            if next.indent != indent {
                break;
            }
            let mut c = self.cursor(next);
            match c.peek() {
                Some(Tok::Ident(w)) if w == "elif" => {
                    c.i += 1;
                    let cond = c.expr()?;
                    c.colon()?;
                    c.end()?;
                    self.pos += 1;
                    branches.push((cond, self.block(indent + 1, next)?));
                }
                Some(Tok::Ident(w)) if w == "else" => {
                    c.i += 1;
                    c.colon()?;
                    c.end()?;
                    self.pos += 1;
                    else_block = Some(self.block(indent + 1, next)?);
                    break;
                }
                _ => break,
            }
        }
        Ok(Stmt {
            kind: StmtKind::If {
                branches,
                else_block,
            },
            pos,
        })
    }

    fn menu(&mut self, indent: usize, header: &Line, pos: Pos) -> Result<Stmt, ScriptError> {
        let mut choices = Vec::new();
        while let Some(l) = self.lines.get(self.pos) {
            if l.indent <= indent {
                break;
            }
            if l.indent > indent + 1 {
                return Err(self.err(l.line, 1, "beklenmeyen girinti / unexpected indentation"));
            }
            let mut c = self.cursor(l);
            let text = match c.peek() {
                Some(Tok::Str(s)) => s.clone(),
                _ => return Err(self.err(
                    l.line,
                    c.col(),
                    "menüde seçenek metni bekleniyordu: \"metin\": / expected a choice: \"text\":",
                )),
            };
            c.i += 1;
            c.colon()?;
            c.end()?;
            self.pos += 1;
            let block = self.block(indent + 2, l)?;
            choices.push(Choice {
                text,
                line_id: l.line_id.clone(),
                pos: Pos {
                    file: self.file,
                    line: l.line,
                    col: l.indent * 4 + 1,
                },
                block,
            });
        }
        if choices.is_empty() {
            return Err(self.err(
                header.line,
                header.end_col,
                "menüde en az bir seçenek olmalı / menu needs at least one choice",
            ));
        }
        Ok(Stmt {
            kind: StmtKind::Menu(choices),
            pos,
        })
    }

    fn battle(
        &mut self,
        mut c: Cursor,
        indent: usize,
        header: &Line,
        pos: Pos,
    ) -> Result<Stmt, ScriptError> {
        let encounter = c.name("karşılaşma / encounter")?;
        let music = if c.accept_ident("music") {
            Some(c.name("müzik / music")?)
        } else {
            None
        };
        let has_block = c.peek() == Some(&Tok::Colon);
        if has_block {
            c.i += 1;
        }
        c.end()?;

        let (mut on_win, mut on_lose) = (None, None);
        if has_block {
            let mut any = false;
            while let Some(l) = self.lines.get(self.pos) {
                if l.indent <= indent {
                    break;
                }
                any = true;
                let mut c = self.cursor(l);
                c.expect_ident("on")?;
                let which = c.ident("win/lose")?;
                c.colon()?;
                c.end()?;
                self.pos += 1;
                let block = self.block(indent + 2, l)?;
                match which.as_str() {
                    "win" => on_win = Some(block),
                    "lose" => on_lose = Some(block),
                    other => return Err(self.err(l.line, 4 * (indent + 1) + 4, format!("'on win' veya 'on lose' bekleniyordu, '{other}' bulundu / expected win or lose"))),
                }
            }
            if !any {
                return Err(self.err(
                    header.line,
                    header.end_col,
                    "'on win:' / 'on lose:' bekleniyordu / expected 'on win:' or 'on lose:'",
                ));
            }
        }
        Ok(Stmt {
            kind: StmtKind::Battle {
                encounter,
                music,
                on_win,
                on_lose,
            },
            pos,
        })
    }
}

/// Reads the tokens of one line.
struct Cursor<'a> {
    line: &'a Line,
    i: usize,
    file: usize,
    file_name: &'a str,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.peek_at(0)
    }

    fn peek_at(&self, n: usize) -> Option<&Tok> {
        self.line.tokens.get(self.i + n).map(|t| &t.tok)
    }

    fn at_end(&self) -> bool {
        self.i >= self.line.tokens.len()
    }

    fn col(&self) -> usize {
        self.line
            .tokens
            .get(self.i)
            .map_or(self.line.end_col, |t| t.col)
    }

    fn pos(&self) -> Pos {
        Pos {
            file: self.file,
            line: self.line.line,
            col: self.col(),
        }
    }

    fn err(&self, msg: impl Into<String>) -> ScriptError {
        ScriptError::new(self.file_name, self.line.line, self.col(), msg)
    }

    fn describe(&self) -> String {
        match self.peek() {
            None => "satır sonu / end of line".into(),
            Some(t) => describe_tok(t),
        }
    }

    fn next(&mut self) -> Option<&Token> {
        let t = self.line.tokens.get(self.i);
        self.i += 1;
        t
    }

    fn ident(&mut self, what: &str) -> Result<String, ScriptError> {
        match self.peek() {
            Some(Tok::Ident(s)) => {
                let s = s.clone();
                self.i += 1;
                Ok(s)
            }
            _ => Err(self.err(format!(
                "{what} bekleniyordu, {} bulundu / expected {what}",
                self.describe()
            ))),
        }
    }

    /// An id: a bare word, or a quoted string (`music "battle_01"`).
    fn name(&mut self, what: &str) -> Result<String, ScriptError> {
        if let Some(Tok::Str(s)) = self.peek() {
            let s = s.clone();
            self.i += 1;
            return Ok(s);
        }
        self.ident(what)
    }

    fn accept_ident(&mut self, word: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Ident(s)) if s == word) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn expect_ident(&mut self, word: &str) -> Result<(), ScriptError> {
        if self.accept_ident(word) {
            Ok(())
        } else {
            Err(self.err(format!(
                "'{word}' bekleniyordu, {} bulundu / expected '{word}'",
                self.describe()
            )))
        }
    }

    fn expect(&mut self, tok: Tok, what: &str) -> Result<(), ScriptError> {
        if self.peek() == Some(&tok) {
            self.i += 1;
            Ok(())
        } else {
            Err(self.err(format!(
                "{what} bekleniyordu, {} bulundu / expected {what}",
                self.describe()
            )))
        }
    }

    fn colon(&mut self) -> Result<(), ScriptError> {
        self.expect(Tok::Colon, "':'")
    }

    fn end(&self) -> Result<(), ScriptError> {
        if self.at_end() {
            Ok(())
        } else {
            Err(self.err(format!(
                "satır sonu bekleniyordu, {} bulundu / expected end of line",
                self.describe()
            )))
        }
    }

    fn int(&mut self, what: &str) -> Result<i64, ScriptError> {
        let neg = self.peek() == Some(&Tok::Minus);
        if neg {
            self.i += 1;
        }
        match self.peek() {
            Some(Tok::Int(n)) => {
                let n = *n;
                self.i += 1;
                Ok(if neg { -n } else { n })
            }
            _ => Err(self.err(format!(
                "{what} (tam sayı) bekleniyordu, {} bulundu / expected an integer",
                self.describe()
            ))),
        }
    }

    fn number(&mut self, what: &str) -> Result<f32, ScriptError> {
        match self.peek() {
            Some(Tok::Int(n)) => {
                let n = *n as f32;
                self.i += 1;
                Ok(n)
            }
            Some(Tok::Float(f)) => {
                let f = *f as f32;
                self.i += 1;
                Ok(f)
            }
            _ => Err(self.err(format!(
                "{what} (sayı) bekleniyordu, {} bulundu / expected a number",
                self.describe()
            ))),
        }
    }

    fn dir(&mut self) -> Result<Dir, ScriptError> {
        let col = self.col();
        let w = self.ident("yön (up/down/left/right) / direction")?;
        Dir::parse(&w).ok_or_else(|| {
            ScriptError::new(
                self.file_name,
                self.line.line,
                col,
                format!("bilinmeyen yön '{w}' (up, down, left, right) / unknown direction"),
            )
        })
    }

    /// `a.b.c`
    fn path(&mut self) -> Result<Vec<String>, ScriptError> {
        let mut parts = vec![self.ident("değişken / variable")?];
        while self.peek() == Some(&Tok::Dot) {
            self.i += 1;
            parts.push(self.ident("alan adı / field name")?);
        }
        Ok(parts)
    }

    // ---- Expressions (lowest to highest precedence) ----

    fn expr(&mut self) -> Result<Expr, ScriptError> {
        self.or_expr()
    }

    fn or_expr(&mut self) -> Result<Expr, ScriptError> {
        let mut left = self.and_expr()?;
        while self.accept_ident("or") {
            left = Expr::Binary(BinOp::Or, Box::new(left), Box::new(self.and_expr()?));
        }
        Ok(left)
    }

    fn and_expr(&mut self) -> Result<Expr, ScriptError> {
        let mut left = self.not_expr()?;
        while self.accept_ident("and") {
            left = Expr::Binary(BinOp::And, Box::new(left), Box::new(self.not_expr()?));
        }
        Ok(left)
    }

    fn not_expr(&mut self) -> Result<Expr, ScriptError> {
        if self.accept_ident("not") {
            return Ok(Expr::Unary(UnOp::Not, Box::new(self.not_expr()?)));
        }
        self.cmp_expr()
    }

    fn cmp_expr(&mut self) -> Result<Expr, ScriptError> {
        let left = self.add_expr()?;
        let op = match self.peek() {
            Some(Tok::EqEq) => BinOp::Eq,
            Some(Tok::NotEq) => BinOp::NotEq,
            Some(Tok::Lt) => BinOp::Lt,
            Some(Tok::Le) => BinOp::Le,
            Some(Tok::Gt) => BinOp::Gt,
            Some(Tok::Ge) => BinOp::Ge,
            Some(Tok::Assign) => {
                return Err(self.err("karşılaştırma için '==' kullanın / use '==' to compare"))
            }
            _ => return Ok(left),
        };
        self.i += 1;
        Ok(Expr::Binary(op, Box::new(left), Box::new(self.add_expr()?)))
    }

    fn add_expr(&mut self) -> Result<Expr, ScriptError> {
        let mut left = self.mul_expr()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Plus) => BinOp::Add,
                Some(Tok::Minus) => BinOp::Sub,
                _ => return Ok(left),
            };
            self.i += 1;
            left = Expr::Binary(op, Box::new(left), Box::new(self.mul_expr()?));
        }
    }

    fn mul_expr(&mut self) -> Result<Expr, ScriptError> {
        let mut left = self.unary_expr()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Star) => BinOp::Mul,
                Some(Tok::Slash) => BinOp::Div,
                _ => return Ok(left),
            };
            self.i += 1;
            left = Expr::Binary(op, Box::new(left), Box::new(self.unary_expr()?));
        }
    }

    fn unary_expr(&mut self) -> Result<Expr, ScriptError> {
        if self.peek() == Some(&Tok::Minus) {
            self.i += 1;
            return Ok(Expr::Unary(UnOp::Neg, Box::new(self.unary_expr()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, ScriptError> {
        let pos = self.pos();
        let described = self.describe();
        let Some(tok) = self.next().map(|t| t.tok.clone()) else {
            self.i -= 1;
            return Err(self.err("ifade bekleniyordu, satır sonu bulundu / expected an expression"));
        };
        match tok {
            Tok::Int(n) => Ok(Expr::Lit(Value::Int(n))),
            Tok::Float(f) => Ok(Expr::Lit(Value::Float(f))),
            Tok::Str(s) => Ok(Expr::Lit(Value::Str(s))),
            Tok::LParen => {
                let e = self.expr()?;
                self.expect(Tok::RParen, "')'")?;
                Ok(e)
            }
            Tok::Ident(w) if w == "true" => Ok(Expr::Lit(Value::Bool(true))),
            Tok::Ident(w) if w == "false" => Ok(Expr::Lit(Value::Bool(false))),
            Tok::Ident(w) if w == "nil" => Ok(Expr::Lit(Value::Nil)),
            Tok::Ident(first) => {
                let mut path = vec![first];
                while self.peek() == Some(&Tok::Dot) {
                    self.i += 1;
                    path.push(self.ident("alan adı / field name")?);
                }
                if self.peek() == Some(&Tok::LParen) {
                    self.i += 1;
                    let mut args = Vec::new();
                    if self.peek() != Some(&Tok::RParen) {
                        loop {
                            args.push(self.expr()?);
                            if self.peek() == Some(&Tok::Comma) {
                                self.i += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(Tok::RParen, "')'")?;
                    return Ok(Expr::Call(path, args, pos));
                }
                Ok(Expr::Path(path, pos))
            }
            _ => {
                self.i -= 1;
                Err(self.err(format!(
                    "ifade bekleniyordu, {described} bulundu / expected an expression"
                )))
            }
        }
    }
}

fn describe_tok(t: &Tok) -> String {
    match t {
        Tok::Ident(s) => format!("'{s}'"),
        Tok::Int(n) => format!("'{n}'"),
        Tok::Float(f) => format!("'{f}'"),
        Tok::Str(s) => format!("\"{s}\""),
        Tok::Colon => "':'".into(),
        Tok::Comma => "','".into(),
        Tok::Dot => "'.'".into(),
        Tok::LParen => "'('".into(),
        Tok::RParen => "')'".into(),
        Tok::Assign => "'='".into(),
        Tok::EqEq => "'=='".into(),
        Tok::NotEq => "'!='".into(),
        Tok::Lt => "'<'".into(),
        Tok::Le => "'<='".into(),
        Tok::Gt => "'>'".into(),
        Tok::Ge => "'>='".into(),
        Tok::Plus => "'+'".into(),
        Tok::Minus => "'-'".into(),
        Tok::Star => "'*'".into(),
        Tok::Slash => "'/'".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(src: &str) -> Program {
        let mut p = Program::default();
        parse_file(&mut p, "t.story", src).unwrap();
        p
    }

    fn err(src: &str) -> ScriptError {
        let mut p = Program::default();
        parse_file(&mut p, "t.story", src).unwrap_err()
    }

    /// Statements of the only label in `src`.
    fn body(src: &str) -> Vec<StmtKind> {
        let p = parse(src);
        let label = p.labels.values().next().unwrap();
        p.blocks[label.block]
            .iter()
            .map(|s| s.kind.clone())
            .collect()
    }

    /// Parses one statement inside a label.
    fn one(stmt: &str) -> StmtKind {
        body(&format!("label a:\n    {stmt}\n")).remove(0)
    }

    /// DESIGN.md §6.1, with the original names.
    const DESIGN_EXAMPLE: &str = r#"
# story/basil_house.story

label basil_kapi:
    show kel happy
    kel "Hey! Sonunda geldin!"                    #line:bh_001
    if flags.basil_evinde_uyudu:
        show kel cry
        kel "...Neden uyanmadın?"                 #line:bh_002
        emotion kel sad
    else:
        show basil neutral
        basil "Çiçekleri suladım bu sabah."       #line:bh_003

    menu:
        "İçeri gir":                              #line:bh_004
            teleport basil_house_inside spawn_door
        "Biraz daha uyu":                         #line:bh_005
            set flags.basil_evinde_uyudu = true
            fade out 1.0
            jump basil_kapi

label kirik_tabela:
    sign "Dikkat: köpek var."                     #line:bh_006

label kanepe_altinda_para:
    if room.picked:                               # bu objenin kalıcı durumu
        narrator "Burada başka bir şey yok."      #line:bh_007
    else:
        give money 250
        narrator "Kanepenin altında para buldun!" #line:bh_008
        set room.picked = true

label haydut_savasi:
    battle haydutlar music battle_01:
        on win:
            give exp 40
            jump haydut_sonrasi
        on lose:
            # yazılmazsa varsayılan: game_over
            novel:
                bg hastane
                show sunny fullbody sad
                narrator "Gözlerini bir hastane odasında açtın..."  #line:bh_009
            teleport hastane spawn_bed
"#;

    #[test]
    fn design_example_parses() {
        let p = parse(DESIGN_EXAMPLE);
        assert_eq!(p.labels.len(), 4);
        let kapi = &p.blocks[p.labels["basil_kapi"].block];
        assert_eq!(kapi.len(), 4);
        assert_eq!(
            kapi[1].kind,
            StmtKind::Say {
                speaker: "kel".into(),
                text: "Hey! Sonunda geldin!".into(),
                line_id: Some("bh_001".into())
            }
        );
        assert_eq!(kapi[1].pos.line, 6);
        let StmtKind::If {
            branches,
            else_block,
        } = &kapi[2].kind
        else {
            panic!()
        };
        assert_eq!(branches.len(), 1);
        assert_eq!(p.blocks[branches[0].1].len(), 3);
        assert_eq!(p.blocks[else_block.unwrap()].len(), 2);

        let StmtKind::Menu(choices) = &kapi[3].kind else {
            panic!()
        };
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[1].text, "Biraz daha uyu");
        assert_eq!(choices[1].line_id.as_deref(), Some("bh_005"));
        assert_eq!(p.blocks[choices[1].block].len(), 3);

        let battle = &p.blocks[p.labels["haydut_savasi"].block][0].kind;
        let StmtKind::Battle {
            encounter,
            music,
            on_win,
            on_lose,
        } = battle
        else {
            panic!()
        };
        assert_eq!(encounter, "haydutlar");
        assert_eq!(music.as_deref(), Some("battle_01"));
        assert_eq!(p.blocks[on_win.unwrap()].len(), 2);
        let lose = &p.blocks[on_lose.unwrap()];
        assert!(matches!(lose[0].kind, StmtKind::Novel(_)));
        assert_eq!(
            lose[1].kind,
            StmtKind::Teleport {
                room: "hastane".into(),
                spawn: "spawn_bed".into()
            }
        );
    }

    #[test]
    fn flow_commands() {
        assert_eq!(one("jump x"), StmtKind::Jump("x".into()));
        assert_eq!(one("call x"), StmtKind::Call("x".into()));
        assert_eq!(one("return"), StmtKind::Return);
        assert_eq!(one("end"), StmtKind::End);
        assert_eq!(one("wait 0.5"), StmtKind::Wait(0.5));
        assert_eq!(one("wait 2"), StmtKind::Wait(2.0));
    }

    #[test]
    fn elif_chain() {
        let b = body("label a:\n    if x == 1:\n        end\n    elif x == 2:\n        end\n    elif not y:\n        end\n    else:\n        end\n    jump a\n");
        assert_eq!(b.len(), 2);
        let StmtKind::If {
            branches,
            else_block,
        } = &b[0]
        else {
            panic!()
        };
        assert_eq!(branches.len(), 3);
        assert!(else_block.is_some());
    }

    #[test]
    fn variable_commands() {
        assert_eq!(
            one("set flags.x = 1 + 2"),
            StmtKind::Set {
                target: vec!["flags".into(), "x".into()],
                value: Expr::Binary(
                    BinOp::Add,
                    Box::new(Expr::Lit(Value::Int(1))),
                    Box::new(Expr::Lit(Value::Int(2)))
                )
            }
        );
        assert_eq!(
            one("emotion ada sad"),
            StmtKind::Emotion {
                who: "ada".into(),
                emotion: "sad".into()
            }
        );
    }

    #[test]
    fn dialogue_commands() {
        assert_eq!(
            one("show ada happy"),
            StmtKind::Show {
                who: "ada".into(),
                kind: ShowKind::Auto,
                emotion: "happy".into()
            }
        );
        assert_eq!(
            one("show ada fullbody sad"),
            StmtKind::Show {
                who: "ada".into(),
                kind: ShowKind::Fullbody,
                emotion: "sad".into()
            }
        );
        assert_eq!(
            one("show ada portrait"),
            StmtKind::Show {
                who: "ada".into(),
                kind: ShowKind::Portrait,
                emotion: String::new()
            }
        );
        assert_eq!(one("hide ada"), StmtKind::Hide("ada".into()));
        assert_eq!(one("bg hastane"), StmtKind::Bg("hastane".into()));
        assert!(matches!(
            body("label a:\n    novel:\n        bg x\n")[0],
            StmtKind::Novel(_)
        ));
    }

    #[test]
    fn world_commands() {
        assert_eq!(
            one("teleport ev kapi_ici"),
            StmtKind::Teleport {
                room: "ev".into(),
                spawn: "kapi_ici".into()
            }
        );
        assert_eq!(
            one("move deniz to 5 3"),
            StmtKind::Move {
                who: "deniz".into(),
                target: MoveTarget::Tile(5, 3)
            }
        );
        assert_eq!(
            one("move deniz right 3"),
            StmtKind::Move {
                who: "deniz".into(),
                target: MoveTarget::Steps(Dir::Right, 3)
            }
        );
        assert_eq!(
            one("move deniz up"),
            StmtKind::Move {
                who: "deniz".into(),
                target: MoveTarget::Steps(Dir::Up, 1)
            }
        );
        assert_eq!(
            one("face ada left"),
            StmtKind::Face {
                who: "ada".into(),
                dir: Dir::Left
            }
        );
        assert_eq!(one("camera shake"), StmtKind::Camera(vec!["shake".into()]));
        assert_eq!(
            one("fade out 1.0"),
            StmtKind::Fade {
                out: true,
                secs: 1.0
            }
        );
        assert_eq!(
            one("fade in"),
            StmtKind::Fade {
                out: false,
                secs: 0.5
            }
        );
        assert_eq!(one("lock_input"), StmtKind::LockInput(true));
        assert_eq!(one("unlock_input"), StmtKind::LockInput(false));
    }

    #[test]
    fn party_commands() {
        assert_eq!(one("join cem"), StmtKind::Join("cem".into()));
        assert_eq!(one("leave cem"), StmtKind::Leave("cem".into()));
        assert_eq!(one("leader bora"), StmtKind::Leader("bora".into()));
        assert_eq!(
            one("outfit ada pajama"),
            StmtKind::Outfit {
                who: "ada".into(),
                outfit: "pajama".into()
            }
        );
        assert_eq!(one("heal party"), StmtKind::Heal("party".into()));
    }

    #[test]
    fn item_and_money_commands() {
        assert_eq!(
            one("give item elma"),
            StmtKind::GiveItem {
                id: "elma".into(),
                count: 1
            }
        );
        assert_eq!(
            one("give item elma 3"),
            StmtKind::GiveItem {
                id: "elma".into(),
                count: 3
            }
        );
        assert_eq!(
            one("take item elma 2"),
            StmtKind::TakeItem {
                id: "elma".into(),
                count: 2
            }
        );
        // let currency = "altın";
        assert_eq!(
            one("give money 250"),
            StmtKind::GiveMoney {
                amount: 250,
                unit: None
            }
        );
        assert_eq!(
            one("take money 5 altın"),
            StmtKind::TakeMoney {
                amount: 5,
                unit: Some("altın".into())
            }
        );
        assert_eq!(
            one("give exp 40"),
            StmtKind::GiveExp {
                amount: 40,
                who: None
            }
        );
        assert_eq!(
            one("give exp 40 ada"),
            StmtKind::GiveExp {
                amount: 40,
                who: Some("ada".into())
            }
        );
        assert!(err("label a:\n    take exp 4\n")
            .message
            .contains("take exp"));
    }

    #[test]
    fn other_commands() {
        assert_eq!(
            one("ambient start kus"),
            StmtKind::Ambient {
                start: true,
                label: "kus".into()
            }
        );
        assert_eq!(
            one("ambient stop kus"),
            StmtKind::Ambient {
                start: false,
                label: "kus".into()
            }
        );
        assert_eq!(one("save_point"), StmtKind::SavePoint);
        assert_eq!(
            one("save_mode disabled"),
            StmtKind::SaveMode("disabled".into())
        );
        assert_eq!(one("autosave"), StmtKind::Autosave);
        assert_eq!(one("music bahce"), StmtKind::Music("bahce".into()));
        assert_eq!(
            one("music \"battle_01\""),
            StmtKind::Music("battle_01".into())
        );
        // A speaker can't be called like a command.
        assert_eq!(one("sfx \"kapi\""), StmtKind::Sfx("kapi".into()));
        assert_eq!(one("sfx kapi"), StmtKind::Sfx("kapi".into()));
        assert_eq!(one("stop music"), StmtKind::StopMusic(None));
        assert_eq!(one("stop music 2"), StmtKind::StopMusic(Some(2.0)));
        assert_eq!(one("game_over"), StmtKind::GameOver);
        assert_eq!(one("credits"), StmtKind::Credits);
        assert_eq!(
            one("emit kapi_acildi"),
            StmtKind::Emit("kapi_acildi".into())
        );
        assert!(matches!(
            one("battle haydutlar"),
            StmtKind::Battle {
                on_win: None,
                on_lose: None,
                ..
            }
        ));
    }

    #[test]
    fn hooks() {
        let p = parse("on game_over:\n    end\non room_enter beyaz_oda:\n    music white_space\n");
        assert_eq!(p.hooks.len(), 2);
        assert_eq!(p.hooks[0].event, "game_over");
        assert_eq!(p.hooks[1].arg.as_deref(), Some("beyaz_oda"));
    }

    #[test]
    fn expression_precedence() {
        let e = parse_expr("c", "not a or b and c == 1 + 2 * 3").unwrap();
        // (not a) or (b and (c == (1 + (2 * 3))))
        let Expr::Binary(BinOp::Or, l, r) = e else {
            panic!()
        };
        assert!(matches!(*l, Expr::Unary(UnOp::Not, _)));
        let Expr::Binary(BinOp::And, _, cmp) = *r else {
            panic!()
        };
        let Expr::Binary(BinOp::Eq, _, sum) = *cmp else {
            panic!()
        };
        let Expr::Binary(BinOp::Add, _, prod) = *sum else {
            panic!()
        };
        assert!(matches!(*prod, Expr::Binary(BinOp::Mul, _, _)));

        assert!(matches!(
            parse_expr("c", "has_item(\"anahtar\")").unwrap(),
            Expr::Call(p, args, _) if p == ["has_item"] && args.len() == 1
        ));
        assert!(matches!(
            parse_expr("c", "party.ada.emotion").unwrap(),
            Expr::Path(p, _) if p.len() == 3
        ));
    }

    #[test]
    fn syntax_errors_are_located() {
        let e = err("label a:\n    jum b\n");
        assert_eq!((e.line, e.col), (2, 5));
        assert!(e.message.contains("bilinmeyen komut 'jum'"));

        let e = err("label a:\n");
        assert_eq!(e.line, 1);
        assert!(e.message.contains("blok"));

        let e = err("label a:\n    if x = 1:\n        end\n");
        assert!(e.message.contains("=="));
        assert_eq!((e.line, e.col), (2, 10));

        let e = err("label a:\n    set party.ada.hp = 3\n");
        assert!(e.message.contains("flags"));

        let e = err("label a:\n    else:\n        end\n");
        assert!(e.message.contains("if"));

        let e = err("label a:\n    menu:\n        jump x\n");
        assert_eq!(e.line, 3);

        let e = err("label a:\n    end\n        end\n");
        assert_eq!(e.line, 3);

        let e = err("label a:\n    move x sideways\n");
        assert!(e.message.contains("yön"));

        let e = err("jump a\n");
        assert!(e.message.contains("en üst seviye"));

        let e = err("label a:\n    end\nlabel a:\n    end\n");
        assert_eq!(e.line, 3);
    }

    #[test]
    fn failed_file_adds_nothing_and_duplicates_across_files_fail() {
        let files = vec![
            ("a.story".to_string(), "label x:\n    jump y\n".to_string()),
            ("b.story".to_string(), "label y:\n    oops\n".to_string()),
            ("c.story".to_string(), "label x:\n    end\n".to_string()),
        ];
        let (p, errors) = parse_files(&files);
        assert_eq!(p.labels.len(), 1);
        assert_eq!(p.blocks.len(), 1);
        let msgs: Vec<String> = errors.iter().map(|e| e.to_string()).collect();
        assert_eq!(msgs.len(), 3, "{msgs:?}");
        assert!(msgs[0].starts_with("b.story:2:5"));
        assert!(msgs[1].starts_with("c.story:1:1") && msgs[1].contains("a.story:1:1"));
        assert!(msgs[2].starts_with("a.story:2:5") && msgs[2].contains("tanımsız label 'y'"));
    }
}
