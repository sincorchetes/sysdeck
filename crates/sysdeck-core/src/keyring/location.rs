//! Where the vault lives, the same for the service and for whoever needs to know whether there is
//! one (the helper of the login manager).

use std::path::PathBuf;

/// Where the vault lives. Started by systemd, it is `$STATE_DIRECTORY` (the unit asks for
/// `sysdeck/keyring` and systemd makes it, for the user alone, before the sandbox closes);
/// started by hand, it is the same place by the same rule: `$XDG_STATE_HOME` or `~/.local/state`,
/// and then `sysdeck/keyring`. Only absolute paths are taken.
pub fn vault_folder(
    state_directory: Option<PathBuf>,
    state_home: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    // systemd may give several, separated by colons: the first is the one asked for.
    let given = state_directory
        .and_then(|paths| {
            paths
                .to_str()
                .and_then(|text| text.split(':').next().map(PathBuf::from))
        })
        .filter(|path| path.is_absolute());
    if given.is_some() {
        return given;
    }
    let state = state_home
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|home| home.join(".local/state")))?;
    Some(state.join("sysdeck/keyring"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> Option<PathBuf> {
        Some(PathBuf::from(text))
    }

    #[test]
    fn systemd_gives_the_folder_and_the_first_of_several_is_taken() {
        assert_eq!(
            vault_folder(path("/home/ana/.local/state/sysdeck/keyring"), None, None),
            path("/home/ana/.local/state/sysdeck/keyring")
        );
        assert_eq!(
            vault_folder(path("/a/keyring:/b/other"), path("/x"), path("/home/ana")),
            path("/a/keyring")
        );
    }

    #[test]
    fn by_hand_it_is_the_state_home_or_under_the_home() {
        assert_eq!(
            vault_folder(None, path("/state"), path("/home/ana")),
            path("/state/sysdeck/keyring")
        );
        assert_eq!(
            vault_folder(None, None, path("/home/ana")),
            path("/home/ana/.local/state/sysdeck/keyring")
        );
        assert_eq!(vault_folder(None, None, None), None);
    }

    #[test]
    fn a_folder_that_is_not_absolute_is_not_used() {
        assert_eq!(
            vault_folder(path("relative"), path("also/relative"), path("/home/ana")),
            path("/home/ana/.local/state/sysdeck/keyring")
        );
    }
}
