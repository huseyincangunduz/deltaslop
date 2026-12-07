//! `deltaslop`: developer CLI.
//!
//! - `check <game_dir>`: reports mistakes (exit code 1 on errors).
//! - `pack <game_dir> [-o out.pak]`: checks, then writes `build/game.pak`.
//! - `lang-extract <game_dir>`: adds `#line` ids and translation tables.

mod lang_extract;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Result};
use tools::check::Report;
use tools::pack::{self, PackError};

const USAGE: &str =
    "kullanım / usage: deltaslop <check|pack|lang-extract> <oyun_klasörü / game_dir> \
                     [pack: -o <çıktı / out.pak>]";

fn main() -> Result<ExitCode> {
    // Data loaders log their own fallbacks; `check` reports them itself, so
    // only errors are shown by default.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("error")).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(cmd), Some(dir)) = (args.first(), args.get(1)) else {
        bail!("{USAGE}");
    };
    let game_dir = Path::new(dir);
    if !matches!(cmd.as_str(), "check" | "pack" | "lang-extract") {
        bail!("bilinmeyen komut / unknown command: {cmd}\n{USAGE}");
    }
    if !game_dir.join("game.ron").is_file() {
        bail!(
            "{}: oyun klasörü değil (game.ron yok) / not a game folder (no game.ron)",
            game_dir.display()
        );
    }
    let rest = &args[2..];
    match cmd.as_str() {
        "check" => {
            if let Some(extra) = rest.first() {
                bail!("beklenmeyen argüman / unexpected argument: {extra}\n{USAGE}");
            }
            Ok(check_cmd(game_dir))
        }
        "pack" => pack_cmd(game_dir, rest),
        _ => lang_extract_cmd(game_dir).map(|()| ExitCode::SUCCESS),
    }
}

fn print_report(report: &Report) {
    for issue in &report.issues {
        println!("{issue}");
    }
    println!(
        "{} dosya, {} hata, {} uyarı / files, errors, warnings",
        report.files,
        report.errors(),
        report.warnings()
    );
}

fn check_cmd(game_dir: &Path) -> ExitCode {
    let report = tools::check::run(game_dir);
    print_report(&report);
    if report.errors() > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn pack_cmd(game_dir: &Path, rest: &[String]) -> Result<ExitCode> {
    let out = match rest {
        [] => pack::default_out(game_dir),
        [flag, out] if flag == "-o" => PathBuf::from(out),
        _ => bail!("{USAGE}"),
    };
    match pack::run(game_dir, &out) {
        Ok(p) => {
            print_report(&p.check);
            for s in &p.skipped {
                println!(
                    "alınmadı (motor bu türü okumaz) / skipped (not an engine file type): {s}"
                );
            }
            println!(
                "{}: {} dosya, {} KiB / files",
                p.out.display(),
                p.files,
                p.bytes / 1024
            );
            Ok(ExitCode::SUCCESS)
        }
        Err(PackError::CheckFailed(_, report)) => {
            print_report(&report);
            eprintln!("hatalar yüzünden paket yapılmadı / not packed because of errors");
            Ok(ExitCode::FAILURE)
        }
        Err(e) => Err(e.into()),
    }
}

fn lang_extract_cmd(game_dir: &Path) -> Result<()> {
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
