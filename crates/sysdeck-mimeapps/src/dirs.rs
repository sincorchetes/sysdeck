use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::limits::MAX_DIRS;

/// Where the files are, by the XDG base directory spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    /// `$XDG_CONFIG_HOME`: holds the one file that is written, `mimeapps.list`.
    pub config_home: PathBuf,
    /// `$XDG_CONFIG_DIRS`, most important first.
    pub config_dirs: Vec<PathBuf>,
    /// `$XDG_DATA_HOME`.
    pub data_home: PathBuf,
    /// `$XDG_DATA_DIRS`, most important first.
    pub data_dirs: Vec<PathBuf>,
}

impl Dirs {
    /// From the environment; `None` if there is no `$HOME` to fall back on.
    pub fn from_env() -> Option<Self> {
        Self::from_vars(|name| std::env::var_os(name))
    }

    /// From any source of variables. A value that is not an absolute path is ignored, as the
    /// spec says; at most 16 folders of each list are kept.
    pub fn from_vars(get: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let absolute = |name: &str| get(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let home = || absolute("HOME");
        let config_home = match absolute("XDG_CONFIG_HOME") {
            Some(path) => path,
            None => home()?.join(".config"),
        };
        let data_home = match absolute("XDG_DATA_HOME") {
            Some(path) => path,
            None => home()?.join(".local/share"),
        };
        let list = |name: &str, default: &str| {
            let value = get(name)
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| default.into());
            absolute_paths(&value)
        };
        Some(Self {
            config_home,
            config_dirs: list("XDG_CONFIG_DIRS", "/etc/xdg"),
            data_home,
            data_dirs: list("XDG_DATA_DIRS", "/usr/local/share:/usr/share"),
        })
    }

    /// The file the user's choices are written to.
    pub fn user_file(&self) -> PathBuf {
        self.config_home.join("mimeapps.list")
    }

    /// `$XDG_DATA_HOME` and then `$XDG_DATA_DIRS`.
    pub(crate) fn data_roots(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(&self.data_home)
            .chain(&self.data_dirs)
            .map(PathBuf::as_path)
    }
}

fn absolute_paths(value: &std::ffi::OsStr) -> Vec<PathBuf> {
    std::env::split_paths(value)
        .filter(|path| path.is_absolute())
        .take(MAX_DIRS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn defaults_come_from_home() {
        let dirs = Dirs::from_vars(vars(&[("HOME", "/home/u")])).unwrap();
        assert_eq!(dirs.config_home, Path::new("/home/u/.config"));
        assert_eq!(dirs.data_home, Path::new("/home/u/.local/share"));
        assert_eq!(dirs.config_dirs, [Path::new("/etc/xdg")]);
        assert_eq!(
            dirs.data_dirs,
            [Path::new("/usr/local/share"), Path::new("/usr/share")]
        );
        assert_eq!(dirs.user_file(), Path::new("/home/u/.config/mimeapps.list"));
    }

    #[test]
    fn variables_win_and_relative_ones_are_ignored() {
        let dirs = Dirs::from_vars(vars(&[
            ("HOME", "/h"),
            ("XDG_CONFIG_HOME", "/c"),
            ("XDG_DATA_HOME", "relative"),
            ("XDG_DATA_DIRS", "/a:b:/c"),
            ("XDG_CONFIG_DIRS", ""),
        ]))
        .unwrap();
        assert_eq!(dirs.config_home, Path::new("/c"));
        assert_eq!(dirs.data_home, Path::new("/h/.local/share"));
        assert_eq!(dirs.data_dirs, [Path::new("/a"), Path::new("/c")]);
        assert_eq!(dirs.config_dirs, [Path::new("/etc/xdg")]);
    }

    #[test]
    fn no_home_and_no_variables_is_none_but_variables_are_enough() {
        assert!(Dirs::from_vars(vars(&[])).is_none());
        assert!(Dirs::from_vars(vars(&[("HOME", "rel")])).is_none());
        let only = [("XDG_CONFIG_HOME", "/c"), ("XDG_DATA_HOME", "/d")];
        assert!(Dirs::from_vars(vars(&only)).is_some());
        assert!(Dirs::from_vars(vars(&[("XDG_CONFIG_HOME", "/c")])).is_none());
        assert!(Dirs::from_vars(vars(&[("XDG_DATA_HOME", "/d")])).is_none());
    }

    #[test]
    fn lists_are_bounded() {
        let many = (0..40)
            .map(|n| format!("/d{n}"))
            .collect::<Vec<_>>()
            .join(":");
        let dirs = Dirs::from_vars(vars(&[("HOME", "/h"), ("XDG_DATA_DIRS", &many)])).unwrap();
        assert_eq!(dirs.data_dirs.len(), MAX_DIRS);
        assert_eq!(dirs.data_dirs[15], Path::new("/d15"));
    }

    #[test]
    fn from_env_reads_the_process_environment() {
        let expected = Dirs::from_vars(|name| std::env::var_os(name));
        assert!(expected.is_some(), "the test environment has a HOME");
        assert_eq!(Dirs::from_env(), expected);
    }

    #[test]
    fn data_roots_start_with_the_home() {
        let dirs = Dirs::from_vars(vars(&[("HOME", "/h")])).unwrap();
        let roots: Vec<_> = dirs.data_roots().collect();
        assert_eq!(roots.len(), 3);
        assert_eq!(roots[0], Path::new("/h/.local/share"));
    }
}
