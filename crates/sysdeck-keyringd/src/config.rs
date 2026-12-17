//! What the service takes from its environment, read in one place and in functions that take
//! the values, so that they can be tried.

use std::{path::PathBuf, time::Duration};

/// Minutes unused before it locks, if nothing says otherwise.
pub const DEFAULT_IDLE_MINUTES: u64 = 15;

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

/// The time unused before it locks: `minutes` is what the variable says, `0` is never, and
/// something that is not a number is the default.
pub fn idle_limit(minutes: Option<&str>) -> Option<Duration> {
    let minutes = minutes
        .and_then(|minutes| minutes.trim().parse().ok())
        .unwrap_or(DEFAULT_IDLE_MINUTES);
    (minutes > 0).then(|| Duration::from_secs(minutes.saturating_mul(60)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> Option<PathBuf> {
        Some(PathBuf::from(text))
    }

    #[test]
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

    #[test]
    fn the_idle_time_is_in_minutes_with_fifteen_by_default_and_zero_for_never() {
        let minutes = |n: u64| Some(Duration::from_secs(n * 60));
        assert_eq!(idle_limit(None), minutes(15));
        assert_eq!(idle_limit(Some("5")), minutes(5));
        assert_eq!(idle_limit(Some(" 1 ")), minutes(1));
        assert_eq!(idle_limit(Some("0")), None);
        assert_eq!(idle_limit(Some("soon")), minutes(15));
        assert_eq!(idle_limit(Some("-3")), minutes(15));
        assert_eq!(
            idle_limit(Some("18446744073709551615")),
            Some(Duration::from_secs(u64::MAX))
        );
    }
}
