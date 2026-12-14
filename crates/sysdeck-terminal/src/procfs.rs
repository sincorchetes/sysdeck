//! What `/proc` says of the programs we started: the folder a shell is in and the name of what
//! runs in front. The processes are our own children, but what a program calls itself, and the
//! name of a folder, is not ours, so it is bounded and cleaned before it is shown.

use std::fs;
use std::path::{Path, PathBuf};

/// The longest path a folder may have for a new shell to start in it: what the system takes.
const LONGEST_PATH: usize = 4096;

/// The most characters of a name that a tab shows.
const LONGEST_TITLE: usize = 16;

/// The folder a process is in, if it is still a folder that exists.
pub fn directory_of(pid: u32) -> Option<PathBuf> {
    let path = fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
    is_usable(&path).then_some(path)
}

fn is_usable(path: &Path) -> bool {
    path.is_absolute() && path.as_os_str().len() <= LONGEST_PATH && path.is_dir()
}

/// The name a process was started with, as the kernel keeps it.
pub fn command_of(pid: u32) -> Option<String> {
    clean(&fs::read_to_string(format!("/proc/{pid}/comm")).ok()?)
}

/// The last part of a path, as a name for a tab.
pub fn folder_name(path: &Path) -> Option<String> {
    match path.file_name() {
        Some(name) => clean(&name.to_string_lossy()),
        None => Some("/".to_owned()),
    }
}

/// Text with no control characters, no longer than a tab shows; `None` if nothing is left.
fn clean(text: &str) -> Option<String> {
    let clean: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(LONGEST_TITLE)
        .collect();
    let clean = clean.trim();
    (!clean.is_empty()).then(|| clean.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_has_no_control_characters_and_is_bounded() {
        assert_eq!(clean("vim\n").as_deref(), Some("vim"));
        assert_eq!(clean("a\x1b]0;x\x07b").as_deref(), Some("a]0;xb"));
        assert_eq!(clean(&"x".repeat(100)).map(|t| t.len()), Some(16));
        assert_eq!(clean("\x1b\x07\n"), None);
        assert_eq!(clean("   "), None);
    }

    #[test]
    fn a_folder_is_named_by_its_last_part_and_the_root_by_a_slash() {
        assert_eq!(
            folder_name(Path::new("/home/me/src")).as_deref(),
            Some("src")
        );
        assert_eq!(folder_name(Path::new("/")).as_deref(), Some("/"));
    }

    #[test]
    fn the_folder_of_a_process_is_the_one_it_is_in() {
        let here = std::env::current_dir().unwrap();
        assert_eq!(directory_of(std::process::id()), Some(here));
    }

    #[test]
    fn a_process_that_is_not_there_has_no_folder_or_name() {
        assert_eq!(directory_of(u32::MAX), None);
        assert_eq!(command_of(u32::MAX), None);
    }

    #[test]
    fn only_a_complete_path_to_a_folder_is_usable() {
        assert!(is_usable(Path::new("/tmp")));
        assert!(!is_usable(Path::new("tmp")));
        assert!(!is_usable(Path::new("/nonexistent/folder")));
        assert!(!is_usable(Path::new("/etc/passwd")));
    }

    #[test]
    fn the_name_of_a_running_program_is_read() {
        assert!(command_of(std::process::id()).is_some());
    }
}
