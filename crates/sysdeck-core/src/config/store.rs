//! The configuration files: the user's own, which is the only one ever written, and the
//! read-only system-wide default under it.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{
    Config, Loaded, file,
    merge::{self, Layer},
};

/// The system-wide default: read as a fallback under the user's file, never written.
pub const SYSTEM_DEFAULT: &str = "/etc/sysdeck/config.toml";
/// Where a link of the user's file must not lead a write: these are read-only or not the user's.
const READ_ONLY_ROOTS: [&str; 2] = ["/etc", "/nix/store"];

#[derive(Debug, Clone)]
pub struct Store {
    pub(super) path: PathBuf,
    pub(super) base: Option<PathBuf>,
    read_only_roots: Vec<PathBuf>,
}

impl Store {
    /// The user's file alone, with no system-wide default under it.
    pub fn at(path: PathBuf) -> Self {
        Self {
            path,
            base: None,
            read_only_roots: READ_ONLY_ROOTS.iter().map(PathBuf::from).collect(),
        }
    }

    /// The same, with `base` read as the default under it.
    pub fn with_base(mut self, base: PathBuf) -> Self {
        self.base = Some(base);
        self
    }

    /// The same, with `roots` as the places that a link of the user's file may not lead a write.
    pub fn with_read_only_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.read_only_roots = roots;
        self
    }

    /// `config.toml` in `$XDG_CONFIG_HOME/sysdeck` or `~/.config/sysdeck`, if there is a
    /// home to put it in, over [`SYSTEM_DEFAULT`].
    pub fn of_user() -> Option<Self> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                let home = PathBuf::from(std::env::var_os("HOME")?);
                home.is_absolute().then(|| home.join(".config"))
            })?;
        Some(Self::at(base.join("sysdeck").join("config.toml")).with_base(SYSTEM_DEFAULT.into()))
    }

    /// The user's file: the one that is written.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The read-only default under the user's file, if there is one.
    pub fn base(&self) -> Option<&Path> {
        self.base.as_deref()
    }

    /// Reads both files. What is not there is the defaults, with nothing wrong.
    pub fn load(&self) -> Loaded {
        let user = Layer::of(&file::bytes(&self.path));
        let base = self.base_layer();
        Loaded {
            config: merge::view(&base, &user),
            problem: user.problem,
            base_problem: base.problem,
        }
    }

    /// Applies `change` to what both files say now and writes into the user's file what it
    /// changed, so two writers do not undo each other and the system-wide default is never
    /// copied. If the file changes between the read and the write (a program that does not wait
    /// its turn), what was read is dropped and `change` is applied again to the new file, a
    /// bounded number of times: no change of another writer is lost. A file that cannot be
    /// understood is kept as `config.toml.broken` before it is replaced.
    pub fn update(&self, change: impl FnMut(&mut Config)) -> io::Result<()> {
        self.update_observed(change, |_| {})
    }

    /// [`Store::update`], telling `after_read` the number of each attempt once the file is read:
    /// the tests change the file there.
    pub(super) fn update_observed(
        &self,
        mut change: impl FnMut(&mut Config),
        mut after_read: impl FnMut(usize),
    ) -> io::Result<()> {
        let target = self.write_target();
        let _turn = file::take_turn(&target)?;
        for attempt in 0..file::ATTEMPTS {
            let seen = file::bytes(&target);
            let user = Layer::of(&seen);
            let base = self.base_layer();
            let before = merge::view(&base, &user);
            let mut after = before.clone();
            change(&mut after);
            let text = merge::user_text(&base.table, &user.table, &before, &after.sanitized())
                .map_err(io::Error::other)?;
            after_read(attempt);
            if file::write_if_unchanged(&target, &text, &seen, user.problem.is_some())? {
                return Ok(());
            }
        }
        Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "the configuration keeps changing under the writer",
        ))
    }

    fn base_layer(&self) -> Layer {
        self.base
            .as_ref()
            .map_or_else(Layer::none, |base| Layer::of(&file::bytes(base)))
    }

    /// Where a write goes: the file a link of the user's leads to (so a dotfile manager keeps its
    /// link), unless that is read-only or not the user's: the link is replaced by a file then.
    fn write_target(&self) -> PathBuf {
        match fs::canonicalize(&self.path) {
            Ok(real)
                if !self
                    .read_only_roots
                    .iter()
                    .any(|root| real.starts_with(root)) =>
            {
                real
            }
            _ => self.path.clone(),
        }
    }
}
