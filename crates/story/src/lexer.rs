//! Turns `.story` text into lines of tokens.
//!
//! The language is line-based: every non-empty line is one statement, and
//! indentation (4 spaces per level) groups lines into blocks. The lexer only
//! measures indentation; the parser builds the blocks.

use crate::error::ScriptError;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
    Colon,
    Comma,
    Dot,
    LParen,
    RParen,
    Assign,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    /// 1-based column, counted in characters.
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// 1-based line number.
    pub line: usize,
    /// Indentation level (spaces / 4).
    pub indent: usize,
    pub tokens: Vec<Token>,
    /// Value of a trailing `#line:<id>` comment: the translation key.
    pub line_id: Option<String>,
    /// Column just past the last token, for "missing ..." errors.
    pub end_col: usize,
}

const INDENT: usize = 4;

/// Lexes a whole file. Stops at the first error.
pub fn lex(file: &str, src: &str) -> Result<Vec<Line>, ScriptError> {
    let mut lines = Vec::new();
    for (i, text) in src.lines().enumerate() {
        if let Some(line) = lex_line(file, i + 1, text)? {
            lines.push(line);
        }
    }
    Ok(lines)
}

fn lex_line(file: &str, line_no: usize, text: &str) -> Result<Option<Line>, ScriptError> {
    // `Vec<char>` lets us index by character, so columns are right for
    // Turkish letters (which take 2 bytes in UTF-8).
    let chars: Vec<char> = text.chars().collect();
    let err = |col: usize, msg: String| ScriptError::new(file, line_no, col, msg);

    let mut i = 0;
    while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
        if chars[i] == '\t' {
            return Err(err(
                i + 1,
                "girintide tab var; 4 boşluk kullanın / tab in indentation, use 4 spaces".into(),
            ));
        }
        i += 1;
    }
    let spaces = i;

    let mut tokens = Vec::new();
    let mut line_id = None;
    while i < chars.len() {
        let c = chars[i];
        let col = i + 1;
        if c == ' ' || c == '\t' {
            i += 1;
            continue;
        }
        if c == '#' {
            let comment: String = chars[i + 1..].iter().collect();
            if let Some(rest) = comment.trim().strip_prefix("line:") {
                // The id is the first word; anything after it is an ordinary
                // comment (`#line:bh_001  # note`), which `lang-extract`
                // relies on when it tags a line that already has a comment.
                let id = rest.split_whitespace().next().unwrap_or("");
                if id.is_empty() || !id.chars().all(is_ident_char) {
                    return Err(err(
                        col,
                        format!("geçersiz #line id '{id}' / invalid #line id"),
                    ));
                }
                line_id = Some(id.to_string());
            }
            break;
        }
        if c == '"' {
            let (s, next) = lex_string(&chars, i).map_err(|m| err(col, m))?;
            tokens.push(Token {
                tok: Tok::Str(s),
                col,
            });
            i = next;
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let mut is_float = false;
            if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                is_float = true;
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let s: String = chars[start..i].iter().collect();
            let tok = if is_float {
                Tok::Float(
                    s.parse()
                        .map_err(|_| err(col, format!("geçersiz sayı / invalid number '{s}'")))?,
                )
            } else {
                Tok::Int(
                    s.parse().map_err(|_| {
                        err(col, format!("sayı çok büyük / number too large '{s}'"))
                    })?,
                )
            };
            tokens.push(Token { tok, col });
            continue;
        }
        if is_ident_char(c) {
            let start = i;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            tokens.push(Token {
                tok: Tok::Ident(chars[start..i].iter().collect()),
                col,
            });
            continue;
        }
        let next = chars.get(i + 1).copied();
        let (tok, len) = match (c, next) {
            ('=', Some('=')) => (Tok::EqEq, 2),
            ('!', Some('=')) => (Tok::NotEq, 2),
            ('<', Some('=')) => (Tok::Le, 2),
            ('>', Some('=')) => (Tok::Ge, 2),
            ('=', _) => (Tok::Assign, 1),
            ('<', _) => (Tok::Lt, 1),
            ('>', _) => (Tok::Gt, 1),
            (':', _) => (Tok::Colon, 1),
            (',', _) => (Tok::Comma, 1),
            ('.', _) => (Tok::Dot, 1),
            ('(', _) => (Tok::LParen, 1),
            (')', _) => (Tok::RParen, 1),
            ('+', _) => (Tok::Plus, 1),
            ('-', _) => (Tok::Minus, 1),
            ('*', _) => (Tok::Star, 1),
            ('/', _) => (Tok::Slash, 1),
            _ => {
                return Err(err(
                    col,
                    format!("beklenmeyen karakter / unexpected character '{c}'"),
                ))
            }
        };
        tokens.push(Token { tok, col });
        i += len;
    }

    if tokens.is_empty() {
        // Blank or comment-only line. A lone `#line:` tag has nothing to tag.
        return Ok(None);
    }
    if spaces % INDENT != 0 {
        return Err(err(
            spaces + 1,
            format!(
                "girinti 4'ün katı olmalı ({spaces} boşluk) / indentation must be a multiple of 4"
            ),
        ));
    }
    let end_col = chars.len() + 1;
    Ok(Some(Line {
        line: line_no,
        indent: spaces / INDENT,
        tokens,
        line_id,
        end_col,
    }))
}

/// Reads a `"..."` string starting at `start`. Returns the text and the
/// index after the closing quote. Escapes: `\"`, `\\`, `\n`.
fn lex_string(chars: &[char], start: usize) -> Result<(String, usize), String> {
    let mut s = String::new();
    let mut i = start + 1;
    while i < chars.len() {
        match chars[i] {
            '"' => return Ok((s, i + 1)),
            '\\' => {
                let esc = chars.get(i + 1).copied();
                match esc {
                    Some('"') => s.push('"'),
                    Some('\\') => s.push('\\'),
                    Some('n') => s.push('\n'),
                    _ => {
                        return Err(format!(
                            "bilinmeyen kaçış dizisi / unknown escape '\\{}'",
                            esc.map(String::from).unwrap_or_default()
                        ))
                    }
                }
                i += 2;
            }
            c => {
                s.push(c);
                i += 1;
            }
        }
    }
    Err("kapanmayan tırnak / unterminated string".into())
}

pub fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> Vec<Tok> {
        lex("t.story", src).unwrap()[0]
            .tokens
            .iter()
            .map(|t| t.tok.clone())
            .collect()
    }

    #[test]
    fn line_id_followed_by_a_comment() {
        let lines = lex("t.story", "kel \"x\"  #line:bh_002  # not\n").unwrap();
        assert_eq!(lines[0].line_id.as_deref(), Some("bh_002"));
        assert!(lex("t.story", "kel \"x\"  #line:\n").is_err());
    }

    #[test]
    fn say_line_with_line_id() {
        let lines = lex("t.story", "    kel \"Merhaba # dünya\"   #line:bh_001\n").unwrap();
        assert_eq!(lines.len(), 1);
        let l = &lines[0];
        assert_eq!((l.line, l.indent), (1, 1));
        assert_eq!(l.line_id.as_deref(), Some("bh_001"));
        assert_eq!(
            l.tokens,
            vec![
                Token {
                    tok: Tok::Ident("kel".into()),
                    col: 5
                },
                Token {
                    tok: Tok::Str("Merhaba # dünya".into()),
                    col: 9
                },
            ]
        );
    }

    #[test]
    fn operators_numbers_and_paths() {
        assert_eq!(
            toks("x.y >= 1.5 != 2 == -3"),
            vec![
                Tok::Ident("x".into()),
                Tok::Dot,
                Tok::Ident("y".into()),
                Tok::Ge,
                Tok::Float(1.5),
                Tok::NotEq,
                Tok::Int(2),
                Tok::EqEq,
                Tok::Minus,
                Tok::Int(3),
            ]
        );
    }

    #[test]
    fn turkish_identifiers_and_columns() {
        let l = &lex("t.story", "set flags.kapı_açık = true").unwrap()[0];
        assert_eq!(l.tokens[3].tok, Tok::Ident("kapı_açık".into()));
        assert_eq!(l.tokens[4].col, 21);
    }

    #[test]
    fn skips_blank_and_comment_lines() {
        let lines = lex("t.story", "\n# yorum\n   \nlabel a:\n").unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].line, 4);
    }

    #[test]
    fn escapes() {
        assert_eq!(toks(r#""a\"b\\c\nd""#), vec![Tok::Str("a\"b\\c\nd".into())]);
    }

    #[test]
    fn errors_have_positions() {
        let e = lex("t.story", "label a:\n\tjump b").unwrap_err();
        assert_eq!((e.line, e.col), (2, 1));
        assert!(e.message.contains("tab"));

        let e = lex("t.story", "  jump b").unwrap_err();
        assert_eq!((e.line, e.col), (1, 3));

        let e = lex("t.story", "kel \"açık").unwrap_err();
        assert_eq!((e.line, e.col), (1, 5));

        let e = lex("t.story", "set x = 1 $ 2").unwrap_err();
        assert_eq!(e.col, 11);
        assert_eq!(
            e.to_string(),
            "t.story:1:11: beklenmeyen karakter / unexpected character '$'"
        );
    }
}
