//! Which application opens a type, in the order of the spec: the user's `mimeapps.list`, then
//! the system's, then what the desktop files say.

use std::collections::HashSet;

use crate::catalog::Catalog;
use crate::dirs::Dirs;
use crate::error::Error;
use crate::limits::MAX_FILE;
use crate::mimeapps::{MimeApps, Section};
use crate::store::load_user;
use crate::textfile::read_text_lenient;

/// The `mimeapps.list` files, the user's first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    user: MimeApps,
    system: Vec<MimeApps>,
}

/// What a type opens with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolution {
    /// The application that opens it: the first default that is installed or, if there is
    /// none, the first candidate.
    pub default: Option<String>,
    /// `true` if `default` is somebody's choice, `false` if it is only the first candidate.
    pub explicit: bool,
    /// Every installed application that may open it, most wanted first: added by the user,
    /// added by the system, then the ones that say so in their own desktop file; none that a
    /// file above removed.
    pub candidates: Vec<String>,
}

impl Config {
    /// Reads the user's file (an error if it cannot be read: see [`load_user`]) and the system's
    /// in the order of the spec: `$XDG_CONFIG_DIRS`, `$XDG_DATA_HOME/applications`,
    /// `$XDG_DATA_DIRS/applications`. A system file that cannot be read is skipped.
    pub fn load(dirs: &Dirs) -> Result<Self, Error> {
        let user = load_user(dirs)?;
        let folders = dirs
            .config_dirs
            .iter()
            .map(|dir| dir.join("mimeapps.list"))
            .chain(
                dirs.data_roots()
                    .map(|dir| dir.join("applications/mimeapps.list")),
            );
        let system = folders
            .filter_map(|file| read_text_lenient(&file, MAX_FILE))
            .filter_map(|text| MimeApps::parse(&text).ok())
            .collect();
        Ok(Self { user, system })
    }

    /// A configuration of what is given (for tests of the code that uses it).
    pub fn new(user: MimeApps, system: Vec<MimeApps>) -> Self {
        Self { user, system }
    }

    /// The user's file, the one that changes.
    pub fn user(&self) -> &MimeApps {
        &self.user
    }

    /// The same configuration with another user's file (after an operation).
    pub fn with_user(mut self, user: MimeApps) -> Self {
        self.user = user;
        self
    }

    /// The default application and the candidates for `mime`.
    pub fn resolve(&self, catalog: &Catalog, mime: &str) -> Resolution {
        let layers = || std::iter::once(&self.user).chain(&self.system);
        let candidates = self.candidates(catalog, mime);
        let chosen = layers()
            .flat_map(|layer| layer.list(Section::Default, mime))
            .find(|id| catalog.app(id).is_some());
        Resolution {
            explicit: chosen.is_some(),
            default: chosen.or_else(|| candidates.first().cloned()),
            candidates,
        }
    }

    fn candidates(&self, catalog: &Catalog, mime: &str) -> Vec<String> {
        let mut removed: HashSet<String> = HashSet::new();
        let mut found: Vec<String> = Vec::new();
        for layer in std::iter::once(&self.user).chain(&self.system) {
            removed.extend(layer.list(Section::Removed, mime));
            let added = layer.list(Section::Added, mime);
            keep(&mut found, added, &removed, catalog);
        }
        let own = catalog.apps_for(mime).map(|app| app.id.clone());
        keep(&mut found, own, &removed, catalog);
        found
    }
}

/// Appends the installed ids that are not removed and not there yet.
fn keep(
    found: &mut Vec<String>,
    ids: impl IntoIterator<Item = String>,
    removed: &HashSet<String>,
    catalog: &Catalog,
) {
    for id in ids {
        if catalog.app(&id).is_some() && !removed.contains(&id) && !found.contains(&id) {
            found.push(id);
        }
    }
}

#[cfg(test)]
mod tests;
