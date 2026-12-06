//! `deltaslop lang-extract <game_dir>` (DESIGN.md §7).
//!
//! 1. Every dialogue line and menu choice in `story/**/*.story` without a
//!    `#line:<id>` tag gets one: `<file name>_<nnn>`, e.g. `bahce_007`.
//!    The tag goes before any comment already on the line.
//! 2. For every language except the source language, `lang/<locale>/<file
//!    name>.ron` is rewritten: one entry per line, in script order, with the
//!    source text as a comment above it. Existing translations are kept;
//!    new entries are empty (= not translated yet, the game shows the
//!    source text). Entries whose line is gone are kept at the end under an
//!    "unused" heading, so no translation is ever lost.
//!
//! Hand-written comments inside the table files are not kept: the files
//! are regenerated. Running the tool twice changes nothing the second time.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use data::lang::{available_locales, lang_dir, parse_table};
use data::GameConfig;
use story::ast::{Program, StmtKind};

/// One translatable line of a script.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// 1-based line number in the file.
    pub line: usize,
    pub text: String,
    pub id: Option<String>,
}

/// Dialogue lines and menu choices of a program parsed from one file, in
/// source order.
pub fn translatable_lines(program: &Program) -> Vec<Line> {
    let mut out = Vec::new();
    for stmt in program.blocks.iter().flatten() {
        match &stmt.kind {
            StmtKind::Say { text, line_id, .. } => out.push(Line {
                line: stmt.pos.line,
                text: text.clone(),
                id: line_id.clone(),
            }),
            StmtKind::Menu(choices) => out.extend(choices.iter().map(|c| Line {
                line: c.pos.line,
                text: c.text.clone(),
                id: c.line_id.clone(),
            })),
            _ => {}
        }
    }
    out.sort_by_key(|l| l.line);
    out
}

/// Byte index of the `#` that starts the line's comment, if any. A `#`
/// inside a string is not a comment.
fn comment_start(line: &str) -> Option<usize> {
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            '#' if !in_string => return Some(i),
            _ => {}
        }
    }
    None
}

/// Gives every line without an id a new one and writes the tags into the
/// source. `taken` holds every id in use (all files); new ids are added.
/// Returns the new source and `(id, text)` for every line.
pub fn tag_source(
    stem: &str,
    src: &str,
    lines: &[Line],
    taken: &mut HashSet<String>,
) -> (String, Vec<(String, String)>) {
    let mut source_lines: Vec<String> = src.split_inclusive('\n').map(String::from).collect();
    let mut counter = 1;
    let mut entries = Vec::new();
    for l in lines {
        let id = match &l.id {
            Some(id) => id.clone(),
            None => {
                let id = loop {
                    let candidate = format!("{stem}_{counter:03}");
                    counter += 1;
                    if taken.insert(candidate.clone()) {
                        break candidate;
                    }
                };
                if let Some(text) = source_lines.get_mut(l.line - 1) {
                    *text = insert_tag(text, &id);
                }
                id
            }
        };
        entries.push((id, l.text.clone()));
    }
    (source_lines.concat(), entries)
}

/// `    ada "Selam"   # not` → `    ada "Selam"  #line:x  # not`
fn insert_tag(line: &str, id: &str) -> String {
    let body = line.trim_end_matches(['\n', '\r']);
    let ending = &line[body.len()..];
    let tagged = match comment_start(body) {
        Some(c) => format!("{}  #line:{id}  {}", body[..c].trim_end(), &body[c..]),
        None => format!("{}  #line:{id}", body.trim_end()),
    };
    format!("{tagged}{ending}")
}

/// A RON string literal.
fn ron_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The text of `lang/<locale>/<stem>.ron`.
pub fn render_table(
    stem: &str,
    entries: &[(String, String)],
    existing: &HashMap<String, String>,
) -> String {
    let mut out = format!(
        "// {stem}.story çevirileri / translations.\n\
         // `deltaslop lang-extract` bu dosyayı yeniden yazar; yorumlar korunmaz.\n\
         // `deltaslop lang-extract` rewrites this file; comments are not kept.\n\
         // Boş metin = henüz çevrilmedi / empty text = not translated yet.\n\
         {{\n"
    );
    let mut used = HashSet::new();
    for (id, source) in entries {
        used.insert(id.as_str());
        let text = existing.get(id).map_or("", String::as_str);
        out.push_str(&format!("    // {}\n", source.replace('\n', "\\n")));
        out.push_str(&format!("    {}: {},\n", ron_string(id), ron_string(text)));
    }
    let mut unused: Vec<(&String, &String)> = existing
        .iter()
        .filter(|(id, _)| !used.contains(id.as_str()))
        .collect();
    unused.sort();
    if !unused.is_empty() {
        out.push_str(
            "\n    // Kullanılmayan: script'te artık yok / unused: no longer in the script\n",
        );
        for (id, text) in unused {
            out.push_str(&format!("    {}: {},\n", ron_string(id), ron_string(text)));
        }
    }
    out.push_str("}\n");
    out
}

/// What one run did, for the summary.
#[derive(Debug, Default)]
pub struct Report {
    pub new_ids: usize,
    pub changed_files: Vec<PathBuf>,
    /// (table file, untranslated entries)
    pub untranslated: Vec<(PathBuf, usize)>,
    pub warnings: Vec<String>,
}

fn story_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            story_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "story") {
            out.push(path);
        }
    }
}

fn write_if_changed(path: &Path, text: &str, report: &mut Report) -> Result<()> {
    if std::fs::read_to_string(path).ok().as_deref() == Some(text) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
        .with_context(|| format!("{}: yazılamadı / could not write", path.display()))?;
    report.changed_files.push(path.to_path_buf());
    Ok(())
}

/// Runs the whole tool on a game folder. Nothing is written if any script
/// or table has an error.
pub fn run(game_dir: &Path) -> Result<Report> {
    let config = GameConfig::load(game_dir)?;
    let targets: Vec<String> = available_locales(game_dir, &config)
        .into_iter()
        .filter(|l| *l != config.source_lang)
        .collect();
    let mut report = Report::default();
    if targets.is_empty() {
        report.warnings.push(format!(
            "hedef dil yok: lang/<dil>/ klasörü oluşturun veya game.ron 'languages' yazın / \
             no target language: create lang/<locale>/ or set 'languages' in game.ron (source: {})",
            config.source_lang
        ));
    }

    // Pass 1: parse everything and collect the ids already in use.
    let mut paths = Vec::new();
    story_files(&game_dir.join("story"), &mut paths);
    paths.sort();
    let mut parsed = Vec::new();
    let mut taken = HashSet::new();
    let mut stems = HashSet::new();
    for path in paths {
        let name = path
            .strip_prefix(game_dir)
            .unwrap_or(&path)
            .display()
            .to_string();
        let src = std::fs::read_to_string(&path)
            .with_context(|| format!("{name}: okunamadı / could not read"))?;
        let mut program = Program::default();
        if let Err(e) = story::parse_file(&mut program, &name, &src) {
            bail!("{e}\nhiçbir dosya değiştirilmedi / no file was changed");
        }
        let lines = translatable_lines(&program);
        for l in &lines {
            if let Some(id) = &l.id {
                if !taken.insert(id.clone()) {
                    report.warnings.push(format!(
                        "{name}:{}: #line:{id} başka bir satırda da var / used twice",
                        l.line
                    ));
                }
            }
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("story")
            .to_string();
        if !stems.insert(stem.clone()) {
            report.warnings.push(format!(
                "{name}: aynı adlı başka bir script var, çeviri tablosunu paylaşacaklar / \
                 another script has the same name; they share a table"
            ));
        }
        parsed.push((path, stem, src, lines));
    }

    // Tables are read before anything is written, so a broken one stops the run.
    let mut tables = Vec::new();
    for (_, stem, _, _) in &parsed {
        for locale in &targets {
            let path = lang_dir(game_dir, locale).join(format!("{stem}.ron"));
            let existing = match std::fs::read_to_string(&path) {
                Ok(src) => parse_table(&src, &path).map_err(|e| {
                    anyhow::anyhow!("{e}\nhiçbir dosya değiştirilmedi / no file was changed")
                })?,
                Err(_) => HashMap::new(),
            };
            tables.push((stem.clone(), path, existing));
        }
    }

    // Pass 2: tag the scripts, then write the tables.
    let mut entries_by_stem: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (path, stem, src, lines) in &parsed {
        report.new_ids += lines.iter().filter(|l| l.id.is_none()).count();
        let (tagged, entries) = tag_source(stem, src, lines, &mut taken);
        write_if_changed(path, &tagged, &mut report)?;
        entries_by_stem
            .entry(stem.clone())
            .or_default()
            .extend(entries);
    }
    for (stem, path, existing) in tables {
        let entries = &entries_by_stem[&stem];
        if entries.is_empty() && existing.is_empty() {
            continue;
        }
        write_if_changed(&path, &render_table(&stem, entries, &existing), &mut report)?;
        let missing = entries
            .iter()
            .filter(|(id, _)| existing.get(id).is_none_or(|t| t.is_empty()))
            .count();
        if missing > 0 {
            report.untranslated.push((path, missing));
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "label a:\n    ada \"Selam # dostum\"   # bir not\n    ada \"Var\"  #line:a_001\n    menu:\n        \"Evet\":\n            end\n        \"Hayır\":  #line:h\n            end\n";

    fn lines_of(src: &str) -> Vec<Line> {
        let mut p = Program::default();
        story::parse_file(&mut p, "a.story", src).unwrap();
        translatable_lines(&p)
    }

    #[test]
    fn finds_lines_and_choices_in_order() {
        let lines = lines_of(SRC);
        let got: Vec<(usize, &str, Option<&str>)> = lines
            .iter()
            .map(|l| (l.line, l.text.as_str(), l.id.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                (2, "Selam # dostum", None),
                (3, "Var", Some("a_001")),
                (5, "Evet", None),
                (7, "Hayır", Some("h")),
            ]
        );
    }

    #[test]
    fn tags_untagged_lines_and_skips_taken_ids() {
        let lines = lines_of(SRC);
        let mut taken: HashSet<String> = ["a_001".to_string(), "h".to_string()].into();
        let (out, entries) = tag_source("a", SRC, &lines, &mut taken);
        assert!(out.contains("    ada \"Selam # dostum\"  #line:a_002  # bir not\n"));
        assert!(out.contains("        \"Evet\":  #line:a_003\n"));
        assert_eq!(
            entries[0],
            ("a_002".to_string(), "Selam # dostum".to_string())
        );
        assert_eq!(entries.len(), 4);

        // The result parses, and a second run changes nothing.
        let again = lines_of(&out);
        assert!(again.iter().all(|l| l.id.is_some()));
        let (out2, entries2) = tag_source("a", &out, &again, &mut taken);
        assert_eq!(out2, out);
        assert_eq!(entries2, entries);
    }

    #[test]
    fn keeps_crlf_line_endings() {
        assert_eq!(insert_tag("x \"a\"\r\n", "i"), "x \"a\"  #line:i\r\n");
        assert_eq!(insert_tag("x \"a\"", "i"), "x \"a\"  #line:i");
    }

    #[test]
    fn table_keeps_translations_and_parses() {
        let entries = vec![
            ("a_1".to_string(), "Selam \"dostum\"\nnasılsın".to_string()),
            ("a_2".to_string(), "Yeni".to_string()),
        ];
        let existing: HashMap<String, String> = [
            ("a_1".to_string(), "Hi \"friend\"\nhow are you".to_string()),
            ("eski".to_string(), "Old".to_string()),
        ]
        .into();
        let text = render_table("a", &entries, &existing);
        assert!(text.contains("// Selam \"dostum\"\\nnasılsın"));
        let back = parse_table(&text, Path::new("a.ron")).unwrap();
        assert_eq!(back["a_1"], "Hi \"friend\"\nhow are you");
        assert_eq!(back["a_2"], "");
        assert_eq!(back["eski"], "Old");
    }

    #[test]
    fn whole_run_on_a_temp_game() {
        let game = std::env::temp_dir().join(format!("deltaslop-extract-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        std::fs::create_dir_all(game.join("story")).unwrap();
        std::fs::create_dir_all(game.join("lang/en-us")).unwrap();
        std::fs::write(game.join("game.ron"), "(source_lang: \"tr-tr\")").unwrap();
        std::fs::write(game.join("story/a.story"), SRC).unwrap();
        std::fs::write(game.join("lang/en-us/a.ron"), "{\"a_001\": \"There is\"}").unwrap();

        let r = run(&game).unwrap();
        assert_eq!(r.new_ids, 2);
        assert_eq!(r.changed_files.len(), 2);
        let table = parse_table(
            &std::fs::read_to_string(game.join("lang/en-us/a.ron")).unwrap(),
            Path::new("a.ron"),
        )
        .unwrap();
        assert_eq!(table.len(), 4);
        assert_eq!(table["a_001"], "There is");
        assert_eq!(r.untranslated[0].1, 3);

        let again = run(&game).unwrap();
        assert_eq!(again.new_ids, 0);
        assert!(again.changed_files.is_empty());

        // A broken script stops the run before anything is written.
        std::fs::write(game.join("story/b.story"), "label b:\n\tada \"x\"\n").unwrap();
        assert!(run(&game).is_err());
        let _ = std::fs::remove_dir_all(&game);
    }
}
