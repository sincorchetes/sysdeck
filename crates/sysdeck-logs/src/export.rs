//! Writing entries to a text file the user names.
//!
//! **A documented exception to "everything goes through D-Bus and systemd"** (see AGENTS.md): the
//! file is written with `std::fs`, as the user. It is made with `create_new`, so nothing is ever
//! replaced, and with mode 0600, because a log may say things only its reader should see.

use std::{
    fs::{self, OpenOptions},
    io::{self, BufWriter, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use sysdeck_core::system_settings::utc_text;

use crate::model::Entry;

/// Longest path taken, in bytes.
const MAX_PATH: usize = 1024;

/// An entry as one line of the file; its texts were cleaned when it was read.
pub fn line(entry: &Entry) -> String {
    let source = match entry.pid {
        Some(pid) => format!("{}[{pid}]", entry.source),
        None => entry.source.clone(),
    };
    format!(
        "{}  {:<6}  {source}: {}",
        utc_text(entry.time),
        entry.priority.word(),
        entry.message
    )
}

/// The name offered for the file: the home folder and the moment.
pub fn suggested(now: u64) -> String {
    let stamp: String = utc_text(now)
        .chars()
        .take(19)
        .filter_map(|c| match c {
            ' ' => Some('-'),
            ':' => None,
            c => Some(c),
        })
        .collect();
    format!("~/sysdeck-log-{stamp}.txt")
}

/// What was typed as a full path: `~/` is the home folder.
pub fn resolve(typed: &str, home: Option<&Path>) -> Option<PathBuf> {
    let typed = typed.trim();
    if typed.is_empty() || typed.len() > MAX_PATH || typed.chars().any(char::is_control) {
        return None;
    }
    let path = match typed.strip_prefix("~/") {
        Some(rest) => home?.join(rest),
        None => PathBuf::from(typed),
    };
    (path.is_absolute() && path.file_name().is_some()).then_some(path)
}

/// Makes the file and writes the lines. A file that could not be written whole is taken away.
pub fn write(path: &Path, lines: &[String]) -> io::Result<()> {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    let mut out = BufWriter::new(file);
    let written = lines
        .iter()
        .try_for_each(|line| writeln!(out, "{line}"))
        .and_then(|()| out.flush());
    if written.is_err() {
        // The file was made a moment ago by this call, so it is this call's to take away.
        let _ = fs::remove_file(path);
    }
    written
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testing::entry;

    #[test]
    fn a_line_says_when_how_bad_who_and_what() {
        assert_eq!(
            line(&entry(0, 3, "a.service", "broke")),
            "2026-05-28 20:26:40 UTC  err     a.service[100]: broke"
        );
        assert_eq!(
            suggested(1_780_000_000_000_000),
            "~/sysdeck-log-2026-05-28-202640.txt"
        );
    }

    #[test]
    fn only_full_paths_are_taken() {
        let home = Path::new("/home/a");
        assert_eq!(
            resolve(" ~/x.txt ", Some(home)),
            Some(PathBuf::from("/home/a/x.txt"))
        );
        assert_eq!(resolve("/tmp/x", None), Some(PathBuf::from("/tmp/x")));
        for refused in ["", "x.txt", "~/x", "/", "/tmp/a\nb"] {
            assert_eq!(resolve(refused, None), None, "{refused:?}");
        }
    }

    #[test]
    fn a_file_is_made_for_its_owner_alone_and_never_replaced() {
        let path = std::env::temp_dir().join(format!("sysdeck-export-{}", std::process::id()));
        let _ = fs::remove_file(&path);
        write(&path, &["one".into(), "two".into()]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\n");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let again = write(&path, &["three".into()]).unwrap_err();
        assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\n");
        fs::remove_file(path).unwrap();
    }
}
