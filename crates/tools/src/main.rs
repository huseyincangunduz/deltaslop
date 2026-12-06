//! `deltaslop`: developer CLI. Subcommands arrive in later milestones
//! (`lang-extract` in M5, `pack` and `check` in M8).

use anyhow::{bail, Result};

const USAGE: &str =
    "kullanım / usage: deltaslop <pack|check|lang-extract> <oyun_klasörü / game_dir>";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some(cmd @ ("pack" | "check" | "lang-extract")) => {
            bail!("`{cmd}` henüz yok / not implemented yet")
        }
        Some(other) => bail!("bilinmeyen komut / unknown command: {other}\n{USAGE}"),
        None => bail!("{USAGE}"),
    }
}
