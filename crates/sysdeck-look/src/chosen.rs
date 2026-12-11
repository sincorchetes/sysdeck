//! Which profile the user chose. The file is read for that one key and nothing else.

use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::{Colors, colors};

/// More than a configuration ever is.
const MOST: u64 = 64 * 1024;

/// `$XDG_CONFIG_HOME/sysdeck`, or `~/.config/sysdeck`.
pub(crate) fn folder() -> Option<PathBuf> {
    folder_from(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
}

fn folder_from(config: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |value: Option<OsString>| value.map(PathBuf::from).filter(|p| p.is_absolute());
    let base = absolute(config).or_else(|| Some(absolute(home)?.join(".config")))?;
    Some(base.join("sysdeck"))
}

/// The colors of the profile in the `config.toml` of this folder.
pub fn in_folder(folder: &Path) -> Colors {
    let mut text = String::new();
    let read = File::open(folder.join("config.toml"))
        .and_then(|file| file.take(MOST).read_to_string(&mut text));
    let table = read.ok().and_then(|_| text.parse::<toml::Table>().ok());
    let key = table
        .as_ref()
        .and_then(|table| table.get("profile"))
        .and_then(toml::Value::as_str);
    colors(key)
}

/// The colors of the profile of the user.
pub fn current() -> Colors {
    folder().map_or_else(|| colors(None), |folder| in_folder(&folder))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::testing::TempDir;
    use crate::{GRUVBOX, LATTE, MOCHA};

    #[test]
    fn the_profile_of_the_file_is_the_one_used() {
        let folder = TempDir::new();
        assert_eq!(in_folder(folder.path()), MOCHA);

        let file = folder.path().join("config.toml");
        fs::write(&file, "profile = \"latte\"\nfolded = true\n").unwrap();
        assert_eq!(in_folder(folder.path()), LATTE);
        fs::write(&file, "[session_power.mains]\nlock_minutes = 1\n").unwrap();
        assert_eq!(in_folder(folder.path()), MOCHA);
        fs::write(&file, "profile = 7\n").unwrap();
        assert_eq!(in_folder(folder.path()), MOCHA);
        fs::write(&file, "profile = \"gruvbox\"\n").unwrap();
        assert_eq!(in_folder(folder.path()), GRUVBOX);
        fs::write(&file, "not toml [").unwrap();
        assert_eq!(in_folder(folder.path()), MOCHA);
    }

    #[test]
    fn the_folder_is_that_of_the_configuration_or_of_the_home() {
        let some = |text: &str| Some(OsString::from(text));
        let found = |config, home| folder_from(config, home);
        assert_eq!(
            found(some("/c"), some("/h")),
            Some(PathBuf::from("/c/sysdeck"))
        );
        let home = Some(PathBuf::from("/h/.config/sysdeck"));
        assert_eq!(found(None, some("/h")), home);
        assert_eq!(found(some("relative"), some("/h")), home);
        assert_eq!(found(None, some("relative")), None);
        assert_eq!(found(None, None), None);
    }

    #[test]
    fn a_file_without_end_is_not_read_whole() {
        let folder = TempDir::new();
        let comments = format!("{}\nprofile = \"latte\"\n", "#".repeat(5_000));
        fs::write(folder.path().join("config.toml"), comments).unwrap();
        assert_eq!(in_folder(folder.path()), LATTE);
        let long = format!("{}\nprofile = \"latte\"\n", "#".repeat(70_000));
        fs::write(folder.path().join("config.toml"), long).unwrap();
        assert_eq!(in_folder(folder.path()), MOCHA);
    }
}
