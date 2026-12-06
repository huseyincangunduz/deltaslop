//! `deltaslop`: developer CLI. `lang-extract` since M5; `pack` and `check`
//! arrive in M8.

mod lang_extract;

use std::path::Path;

use anyhow::{bail, Result};

const USAGE: &str =
    "kullanım / usage: deltaslop <pack|check|lang-extract> <oyun_klasörü / game_dir>";

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match (args.first().map(String::as_str), args.get(1)) {
        (Some("lang-extract"), Some(dir)) => lang_extract_cmd(Path::new(dir)),
        (Some(cmd @ ("pack" | "check")), _) => {
            bail!("`{cmd}` henüz yok (M8) / not implemented yet")
        }
        (Some("lang-extract"), None) => bail!("{USAGE}"),
        (Some(other), _) => bail!("bilinmeyen komut / unknown command: {other}\n{USAGE}"),
        (None, _) => bail!("{USAGE}"),
    }
}

fn lang_extract_cmd(game_dir: &Path) -> Result<()> {
    if !game_dir.is_dir() {
        bail!(
            "{}: oyun klasörü bulunamadı / game folder not found",
            game_dir.display()
        );
    }
    let report = lang_extract::run(game_dir)?;
    for w in &report.warnings {
        eprintln!("uyarı / warning: {w}");
    }
    println!("{} yeni #line id / new ids", report.new_ids);
    for path in &report.changed_files {
        println!("güncellendi / updated: {}", path.display());
    }
    for (path, n) in &report.untranslated {
        println!("{}: {n} satır çevrilmedi / untranslated", path.display());
    }
    if report.changed_files.is_empty() {
        println!("değişiklik yok / nothing changed");
    }
    Ok(())
}
