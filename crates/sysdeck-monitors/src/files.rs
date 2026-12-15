//! Where the files are, all of the user alone. `monitors` beside sysdeck's configuration is
//! what was confirmed and lasts; in the folder of the running session, `seen` is what the
//! compositor says and `trial` a change not confirmed yet.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

use crate::{Entry, parse, render};

const MAX_BYTES: u64 = 64 * 1024;

/// A path that an environment variable holds, if it is absolute.
fn absolute(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// `$XDG_CONFIG_HOME`, or `~/.config`.
fn config_home() -> Option<PathBuf> {
    absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|home| home.join(".config")))
}

#[derive(Debug, Clone)]
pub struct Folders {
    /// `~/.config/sysdeck`
    pub config: PathBuf,
    /// `$XDG_RUNTIME_DIR/sysdeck-wm/<display>`
    pub session: PathBuf,
}

impl Folders {
    /// Those of the user, for the compositor that listens on `display`.
    pub fn of_user(display: &OsString) -> Option<Self> {
        Self::in_folders(config_home()?, &absolute("XDG_RUNTIME_DIR")?, display)
    }

    /// The folder of the configuration of sysdeck, which needs no session: `~/.config/sysdeck`.
    pub fn user_config() -> Option<PathBuf> {
        config_home().map(|home| home.join("sysdeck"))
    }

    /// Those of the session this program is in. A program that the compositor starts has no
    /// `WAYLAND_DISPLAY` (it gets a connection of its own), and is told the name in
    /// `SYSDECK_WM_DISPLAY`; one started by hand in the session has `WAYLAND_DISPLAY`.
    pub fn of_session() -> Option<Self> {
        let display = display_of(
            std::env::var_os("SYSDECK_WM_DISPLAY"),
            std::env::var_os("WAYLAND_DISPLAY"),
        )?;
        Self::of_user(&display)
    }

    fn in_folders(config: PathBuf, runtime: &Path, display: &OsString) -> Option<Self> {
        let mut parts = Path::new(display).components();
        // One plain name: it becomes part of a path.
        let (Some(Component::Normal(display)), None) = (parts.next(), parts.next()) else {
            return None;
        };
        Some(Self {
            config: config.join("sysdeck"),
            session: runtime.join("sysdeck-wm").join(display),
        })
    }

    pub fn saved(&self) -> PathBuf {
        self.config.join("monitors")
    }

    pub fn seen(&self) -> PathBuf {
        self.session.join("seen")
    }

    pub fn trial(&self) -> PathBuf {
        self.session.join("trial")
    }

    /// How many sessions of capture are open, see [`crate::capture`].
    pub fn capture(&self) -> PathBuf {
        self.session.join("capture")
    }

    /// The area to record, which the user chose by dragging, see [`crate::capture::pick`].
    pub fn record_area(&self) -> PathBuf {
        self.session.join("record-area")
    }

    /// The request to stop recording, see [`crate::capture::ask_stop`].
    pub fn record_stop(&self) -> PathBuf {
        self.session.join("record-stop")
    }

    /// A request to record, from the bar, see [`crate::record`].
    pub fn record_request(&self) -> PathBuf {
        self.session.join("record-request")
    }

    /// A request to give a window the focus, from the bar, see [`crate::focus`].
    pub fn focus_request(&self) -> PathBuf {
        self.session.join("focus-request")
    }

    /// The windows there are, for the bar to offer them to record, see [`crate::record`].
    pub fn windows(&self) -> PathBuf {
        self.session.join("windows")
    }

    /// Since when (seconds of the clock) a recording is going on, see [`crate::record`].
    pub fn recording(&self) -> PathBuf {
        self.session.join("recording")
    }

    /// The recording is paused while this is there, see [`crate::capture::toggle_pause`].
    pub fn record_pause(&self) -> PathBuf {
        self.session.join("record-pause")
    }

    /// The request to dim the screens, see [`crate::dim`].
    pub fn dim(&self) -> PathBuf {
        self.session.join("dim")
    }
}

/// The entries of a file; none if it is not there.
pub fn read(path: &Path) -> io::Result<Vec<Entry>> {
    match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
        Ok(found) if !found.is_file() || found.len() > MAX_BYTES => {
            Err(io::Error::other("it is not a small file"))
        }
        Ok(_) => Ok(parse(&fs::read_to_string(path)?)),
    }
}

/// Writes the whole file through one of its own renamed over it, so it is never read halfway.
pub fn write(path: &Path, entries: &[Entry]) -> io::Result<()> {
    let folder = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let temporary = folder.join(format!(".monitors.{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(render(entries).as_bytes())?;
    fs::rename(&temporary, path)
}

/// The session a program is in: the one the compositor named, else the one it is shown on.
fn display_of(compositor: Option<OsString>, wayland: Option<OsString>) -> Option<OsString> {
    compositor.filter(|name| !name.is_empty()).or(wayland)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::Wish;

    use crate::testing::TempDir;

    #[test]
    fn a_file_is_written_for_the_user_alone_and_read_back() {
        let home = TempDir::new();
        let path = home.path().join("deep/monitors");
        assert_eq!(read(&path).unwrap(), []);
        let entries = vec![Entry::wanted("DP-1", Wish::default())];
        write(&path, &entries).unwrap();
        assert_eq!(read(&path).unwrap(), entries);
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_big_file_or_a_folder_is_not_read() {
        let home = TempDir::new();
        let path = home.path().join("monitors");
        let most = usize::try_from(MAX_BYTES).unwrap();
        fs::write(&path, "#".repeat(most)).unwrap();
        assert!(read(&path).is_ok());
        fs::write(&path, "#".repeat(most + 1)).unwrap();
        assert!(read(&path).is_err());
        assert!(read(home.path()).is_err());
        // Not being there is one thing; not being reachable is an error.
        assert!(read(&path.join("under-a-file")).is_err());
    }

    #[test]
    fn the_display_is_one_plain_name() {
        let of = |display: &str| {
            Folders::in_folders("/c".into(), Path::new("/r"), &OsString::from(display))
        };
        let folders = of("wayland-1").unwrap();
        assert_eq!(folders.saved(), Path::new("/c/sysdeck/monitors"));
        assert_eq!(folders.seen(), Path::new("/r/sysdeck-wm/wayland-1/seen"));
        assert_eq!(folders.trial(), Path::new("/r/sysdeck-wm/wayland-1/trial"));
        for bad in ["", "..", "/x", "a/b"] {
            assert!(of(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_session_is_the_one_the_compositor_named_and_else_the_one_it_is_shown_on() {
        let os = |text: &str| Some(OsString::from(text));
        assert_eq!(
            display_of(os("wayland-1"), os("wayland-9")),
            os("wayland-1")
        );
        assert_eq!(display_of(os("wayland-1"), None), os("wayland-1"));
        assert_eq!(display_of(None, os("wayland-9")), os("wayland-9"));
        assert_eq!(display_of(os(""), os("wayland-9")), os("wayland-9"));
        assert_eq!(display_of(None, None), None);
    }
}
