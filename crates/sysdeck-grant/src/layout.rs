//! Where things are. On a machine everything is under `/` and root's; a test gives a folder of
//! its own and its own user.

use std::path::{Path, PathBuf};

use crate::Grant;

pub const GRANTS: &str = "/usr/share/sysdeck/grants";
pub const TMPFILES: &str = "/etc/tmpfiles.d";
const STATE: &str = "/var/lib/sysdeck/grants";

#[derive(Debug, Clone)]
pub struct Layout {
    /// The folder every other path is under.
    pub root: PathBuf,
    /// The files of rules that the package installed.
    pub grants: PathBuf,
    /// The folder `systemd-tmpfiles` reads at every boot.
    pub tmpfiles: PathBuf,
    /// The records of how things were.
    pub state: PathBuf,
    /// The user whose files are believed: the rules and the records must be this user's, and
    /// nobody else may write them.
    pub owner: u32,
    /// The group that takes back what has no record.
    pub root_gid: u32,
}

impl Layout {
    /// The machine: `/`, and root.
    pub fn system() -> Self {
        Self {
            root: "/".into(),
            grants: GRANTS.into(),
            tmpfiles: TMPFILES.into(),
            state: STATE.into(),
            owner: 0,
            root_gid: 0,
        }
    }

    /// The file of rules that the package installed for `grant`.
    pub fn source(&self, grant: Grant) -> PathBuf {
        self.grants.join(format!("{}.conf", grant.name()))
    }

    /// The name of the copy that `systemd-tmpfiles` reads.
    pub fn applied_name(grant: Grant) -> String {
        format!("sysdeck-{}.conf", grant.name())
    }

    pub fn record_name(grant: Grant) -> String {
        format!("{}.before", grant.name())
    }

    /// A path of the layout as the rest of the machine names it: under the root.
    pub fn outside(&self, path: &Path) -> PathBuf {
        self.root.join(path.strip_prefix("/").unwrap_or(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_machine_is_under_the_root_folder_and_roots() {
        let layout = Layout::system();
        assert_eq!(layout.root, Path::new("/"));
        assert_eq!((layout.owner, layout.root_gid), (0, 0));
        assert_eq!(
            layout.source(Grant::Groupd),
            Path::new("/usr/share/sysdeck/grants/groupd.conf")
        );
        assert_eq!(layout.tmpfiles, Path::new("/etc/tmpfiles.d"));
        assert_eq!(layout.state, Path::new("/var/lib/sysdeck/grants"));
        assert_eq!(
            layout.outside(&layout.tmpfiles),
            Path::new("/etc/tmpfiles.d")
        );
    }

    #[test]
    fn the_names_of_a_grant_are_made_of_its_own() {
        assert_eq!(Layout::applied_name(Grant::Netd), "sysdeck-netd.conf");
        assert_eq!(Layout::record_name(Grant::Netd), "netd.before");
    }

    #[test]
    fn a_path_is_named_under_the_root_of_a_test() {
        let layout = Layout {
            root: "/tmp/t".into(),
            ..Layout::system()
        };
        assert_eq!(
            layout.outside(Path::new("/etc/tmpfiles.d")),
            Path::new("/tmp/t/etc/tmpfiles.d")
        );
        assert_eq!(layout.outside(Path::new("etc")), Path::new("/tmp/t/etc"));
    }
}
