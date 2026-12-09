//! The booleans of the SELinux policy, as selinuxfs shows them: one file per boolean, holding the
//! value it has now and the one waiting to be committed (`1 0`).
//!
//! Part of the exception of `mac` (read only, unprivileged, regular files only, cleaned). The names
//! are the policy's, so they are checked before they are used anywhere.

use std::{fs, path::Path};

use super::read;

/// Where the booleans are, under the root of the system.
pub const SELINUX_BOOLEANS: &str = "sys/fs/selinux/booleans";
/// Most booleans listed, and longest name: the policy of a distribution has a few hundred.
const MOST: usize = 2048;
const LONGEST_NAME: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Boolean {
    pub name: String,
    /// What the policy does now.
    pub on: bool,
    /// What it will do once committed; a different value is a change someone left waiting.
    pub pending: bool,
}

/// Whether the name could be the one of a boolean: letters, digits and underscores, so that it can
/// never be a path.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= LONGEST_NAME
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The booleans under the root of the system, by name; none without SELinux.
pub fn booleans(root: &Path) -> Vec<Boolean> {
    booleans_in(&root.join(SELINUX_BOOLEANS))
}

/// The booleans in a folder of selinuxfs.
pub fn booleans_in(dir: &Path) -> Vec<Boolean> {
    let Ok(entries) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut found: Vec<Boolean> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| one(dir, entry.file_name().to_str()?))
        .take(MOST)
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// One boolean of the folder, if the file is one.
pub fn one(dir: &Path, name: &str) -> Option<Boolean> {
    if !valid_name(name) {
        return None;
    }
    let text = read(&dir.join(name))?;
    let mut values = text.split_whitespace();
    let on = values.next()?;
    let pending = values.next().unwrap_or(on);
    Some(Boolean {
        name: name.to_owned(),
        on: on == "1",
        pending: pending == "1",
    })
}

#[cfg(test)]
mod tests {
    use super::{super::tests::tree, *};

    #[test]
    fn they_are_listed_by_name_with_their_value_and_what_is_pending() {
        let tree = tree(&[
            ("sys/fs/selinux/booleans/httpd_can_network_connect", "1 1\n"),
            ("sys/fs/selinux/booleans/allow_ftpd_anon_write", "0 1"),
            ("sys/fs/selinux/booleans/zebra_write_config", "0"),
        ]);
        let list = booleans(tree.path());
        let names: Vec<_> = list.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "allow_ftpd_anon_write",
                "httpd_can_network_connect",
                "zebra_write_config"
            ]
        );
        assert_eq!((list[0].on, list[0].pending), (false, true));
        assert_eq!((list[1].on, list[1].pending), (true, true));
        assert_eq!(
            (list[2].on, list[2].pending),
            (false, false),
            "no pending means as it is"
        );
    }

    #[test]
    fn a_machine_without_selinux_has_none() {
        assert!(booleans(tree(&[("sys/kernel/security/lsm", "apparmor")]).path()).is_empty());
    }

    #[test]
    fn names_that_could_be_paths_are_left_out() {
        for bad in ["", "a b", "a.b", "a-b", &"x".repeat(200)] {
            assert!(!valid_name(bad), "{bad:?}");
        }
        assert!(valid_name("httpd_can_network_connect2"));
        let tree = tree(&[
            ("sys/fs/selinux/booleans/ok_one", "1 1"),
            ("sys/fs/selinux/booleans/not.ok", "1 1"),
        ]);
        assert_eq!(booleans(tree.path()).len(), 1);
    }

    #[test]
    fn a_folder_is_not_a_boolean() {
        let tree = tree(&[("sys/fs/selinux/booleans/sub/file", "1 1")]);
        assert!(booleans(tree.path()).is_empty());
    }
}
