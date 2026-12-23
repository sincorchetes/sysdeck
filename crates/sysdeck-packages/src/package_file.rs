//! A package that is a file, and what it says of itself.

use sysdeck_packagekit::{Details, PackageId, clean};

use crate::file::Pin;

/// A package that is a file, and what it says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageFile {
    pub path: String,
    pub name: String,
    pub version: String,
    /// Its summary and size, to be read before saying yes.
    pub about: String,
    /// Only trusted: nothing unsigned goes in without being asked for by name.
    pub trusted: bool,
    /// The file as it was when the user typed its path: it is checked again right before
    /// PackageKit is asked to read it.
    pub pin: Pin,
}

impl PackageFile {
    pub fn new(path: String, id: Option<&PackageId>, details: &Details, pin: Pin) -> Self {
        let file = path.rsplit('/').next().unwrap_or_default();
        Self {
            name: id.map_or_else(|| clean(file, 100, false), |id| id.name().to_owned()),
            version: id.map_or_else(String::new, |id| id.version().to_owned()),
            about: format!(
                "{}  ({:.1} MiB)",
                details.summary,
                details.size as f64 / 1_048_576.0
            ),
            path,
            trusted: true,
            pin,
        }
    }
}
