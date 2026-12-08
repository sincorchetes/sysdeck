//! Bounded read-only XDG `.desktop` discovery and `$PATH` executable resolution.
//!
//! Documented exception to "everything goes through D-Bus and systemd": desktop entry catalogs have
//! no D-Bus source, so standard XDG `applications/` directories (including NixOS and Flatpak paths)
//! are read unprivileged (regular files up to 16 KiB each, at most 512 entries, zero spawned
//! processes).

use std::{
    collections::HashSet,
    fs::{self, File},
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use sysdeck_core::favorite_app::{parse_exec_line, valid_desktop_id, valid_program};

use crate::model::{DesktopApp, MAX_DESKTOP_APPS, clean};

const MAX_FILE_BYTES: u64 = 16 * 1024;
const MAX_DIRS: usize = 16;
const MAX_DIR_ENTRIES: usize = 1024;

pub fn default_application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push = |p: PathBuf| {
        if p.is_absolute() && !dirs.contains(&p) && dirs.len() < MAX_DIRS {
            dirs.push(p);
        }
    };
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from) {
        push(xdg.join("applications"));
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        push(home.join(".local/share/applications"));
        push(home.join(".local/share/flatpak/exports/share/applications"));
        push(home.join(".nix-profile/share/applications"));
    }
    if let Ok(user) = std::env::var("USER")
        && !user.is_empty()
        && !user.contains('/')
    {
        push(PathBuf::from(format!(
            "/etc/profiles/per-user/{user}/share/applications"
        )));
    }
    push(PathBuf::from("/run/current-system/sw/share/applications"));
    push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    if let Some(data_dirs) = std::env::var_os("XDG_DATA_DIRS") {
        for part in std::env::split_paths(&data_dirs) {
            push(part.join("applications"));
        }
    }
    push(PathBuf::from("/usr/local/share/applications"));
    push(PathBuf::from("/usr/share/applications"));
    dirs
}

pub fn scan_dirs(dirs: &[PathBuf], locale: &str) -> Vec<DesktopApp> {
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    let lang = locale.split(['-', '_']).next().unwrap_or("en");
    for dir in dirs.iter().take(MAX_DIRS) {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .take(MAX_DIR_ENTRIES)
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        paths.sort();
        for path in paths {
            if apps.len() >= MAX_DESKTOP_APPS {
                break;
            }
            let Some(id) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !valid_desktop_id(id) || !seen.insert(id.to_owned()) {
                continue;
            }
            if let Some(app) = read_desktop_file(&path, id, lang) {
                apps.push(app);
            }
        }
    }
    apps.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    apps
}

fn read_desktop_file(path: &Path, desktop_id: &str, lang: &str) -> Option<DesktopApp> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    parse_desktop_entry(&text, desktop_id, lang)
}

pub fn parse_desktop_entry(text: &str, desktop_id: &str, lang: &str) -> Option<DesktopApp> {
    let mut in_entry = false;
    let mut kind = String::new();
    let mut name = String::new();
    let mut name_loc = String::new();
    let mut comment = String::new();
    let mut comment_loc = String::new();
    let mut exec = String::new();
    let mut categories = String::new();
    let mut terminal = false;
    let mut hidden = false;

    let name_k = format!("Name[{lang}]");
    let comment_k = format!("Comment[{lang}]");

    for raw in text.lines().take(300) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if in_entry {
                break;
            }
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "Type" => kind = v.to_owned(),
            "Name" => name = clean(v),
            "Comment" | "GenericName" if comment.is_empty() => comment = clean(v),
            "Exec" => exec = v.to_owned(),
            "Terminal" => terminal = v.eq_ignore_ascii_case("true"),
            "NoDisplay" | "Hidden" if v.eq_ignore_ascii_case("true") => hidden = true,
            "Categories" => {
                categories = clean(
                    &v.split(';')
                        .filter(|s| !s.is_empty())
                        .take(4)
                        .collect::<Vec<_>>()
                        .join(", "),
                );
            }
            _ if k == name_k => name_loc = clean(v),
            _ if k == comment_k => comment_loc = clean(v),
            _ => {}
        }
    }
    if hidden || kind != "Application" {
        return None;
    }
    let chosen_name = if !name_loc.is_empty() { name_loc } else { name };
    if chosen_name.is_empty() {
        return None;
    }
    let (program, args) = parse_exec_line(&exec).ok()?;
    Some(DesktopApp {
        desktop_id: desktop_id.to_owned(),
        name: chosen_name,
        summary: if !comment_loc.is_empty() {
            comment_loc
        } else {
            comment
        },
        program,
        args,
        terminal,
        categories,
    })
}

/// Resolves a validated program name or absolute path to an executable regular file that is NOT
/// world-writable (`0o002`), as required by `systemd` `StartTransientUnit` `ExecStart` (`a(sasb)`).
pub fn resolve_executable(program: &str, search_dirs: &[PathBuf]) -> Result<String, String> {
    if !valid_program(program) {
        return Err("refused malformed program name".into());
    }
    let candidates: Vec<PathBuf> = if program.starts_with('/') {
        vec![PathBuf::from(program)]
    } else {
        search_dirs
            .iter()
            .filter(|d| d.is_absolute())
            .take(64)
            .map(|d| d.join(program))
            .collect()
    };
    for cand in candidates {
        let Ok(meta) = fs::metadata(&cand) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let mode = meta.permissions().mode();
        if mode & 0o111 == 0 {
            continue;
        }
        if mode & 0o002 != 0 {
            return Err(format!(
                "refused world-writable executable {}",
                cand.display()
            ));
        }
        if let Some(s) = cand.to_str().filter(|s| !s.chars().any(char::is_control)) {
            return Ok(s.to_owned());
        }
    }
    Err(format!("executable '{program}' was not found in PATH"))
}

pub fn system_path_dirs() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
