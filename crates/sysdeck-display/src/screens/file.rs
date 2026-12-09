//! `outputs.kdl`, beside sysdeck's configuration: the monitors that were confirmed, which the
//! desktop session reads. The file is ours, one block for each monitor, and the blocks of the
//! monitors that are not plugged in are kept.

use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use sysdeck_core::config::Store;

use super::model::Settings;

const MAX_BYTES: u64 = 16 * 1024;
const HEADER: &str = "// Written by sysdeck (Display panel). Changes made here by hand are lost.\n";

pub fn of_user() -> Option<PathBuf> {
    Store::of_user().map(|store| store.path().with_file_name("outputs.kdl"))
}

fn block(name: &str, settings: &Settings) -> String {
    let mut lines = vec![format!("output \"{name}\" {{")];
    if !settings.on {
        lines.push("    off".into());
    }
    if let Some(mode) = settings.mode {
        let (width, height) = (mode.width, mode.height);
        lines.push(format!("    mode \"{width}x{height}@{:.3}\"", mode.hertz()));
    }
    if let Some(scale) = settings.scale {
        lines.push(format!("    scale {scale}"));
    }
    lines.push(format!("    transform \"{}\"", settings.transform.config()));
    if let Some((x, y)) = settings.position {
        lines.push(format!("    position x={x} y={y}"));
    }
    lines.push("}\n".into());
    lines.join("\n")
}

/// The blocks of the other monitors, as they are.
fn others(text: &str, name: &str) -> String {
    let opening = format!("output \"{name}\" {{");
    let mut kept = String::new();
    let mut keeping = false;
    for line in text.lines() {
        if line.starts_with("output \"") {
            keeping = line != opening;
        }
        if keeping {
            kept.push_str(line);
            kept.push('\n');
        }
        if line == "}" {
            keeping = false;
        }
    }
    kept
}

fn read(path: &Path) -> io::Result<String> {
    match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
        Ok(found) if !found.is_file() || found.len() > MAX_BYTES => {
            Err(io::Error::other("outputs.kdl is not a small file"))
        }
        Ok(_) => fs::read_to_string(path),
    }
}

/// Writes one monitor into the file, through a file of its own renamed over it.
pub fn save(path: &Path, name: &str, settings: &Settings) -> io::Result<()> {
    let folder = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let text = format!(
        "{HEADER}{}{}",
        others(&read(path)?, name),
        block(name, settings)
    );
    let temporary = folder.join(format!(".outputs.kdl.{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(text.as_bytes())?;
    fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests;
