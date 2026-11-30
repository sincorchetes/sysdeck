//! Who the agent authenticates as: polkit offers a list of identities (the
//! administrators for an `auth_admin` action) and the password of one of them will do.

use std::{collections::HashMap, fs, path::Path};

use sysdeck_core::host::process::parse;
use zbus::OwnedVariant;

/// A polkit identity: its kind (`unix-user`...) and its details (`uid`...).
pub type Identity = (String, HashMap<String, OwnedVariant>);

/// The name of the user to authenticate as: the one running the agent when polkit
/// lists them (an administrator typing their own password), else the first user it
/// lists that has a name.
pub fn choose(
    identities: &[Identity],
    own_uid: u32,
    users: &HashMap<u32, String>,
) -> Option<String> {
    let candidates: Vec<(u32, &String)> = identities
        .iter()
        .filter(|(kind, _)| kind == "unix-user")
        .filter_map(|(_, details)| {
            let uid = u32::try_from(details.get("uid")?.clone()).ok()?;
            Some((uid, users.get(&uid)?))
        })
        .collect();
    candidates
        .iter()
        .find(|(uid, _)| *uid == own_uid)
        .or(candidates.first())
        .map(|(_, name)| (*name).clone())
}

/// User names by id from a `passwd` file; none if it cannot be read.
pub fn load_users(passwd: &Path) -> HashMap<u32, String> {
    parse::passwd(&fs::read_to_string(passwd).unwrap_or_default())
}

/// The user id this process runs as, `u32::MAX` (nobody) if it cannot be read.
pub fn own_uid() -> u32 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| parse::uid(&status))
        .unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use zbus::Variant;

    use super::*;

    fn user(uid: u32) -> Identity {
        let uid = OwnedVariant::try_from(Variant::from(uid)).unwrap();
        ("unix-user".into(), HashMap::from([("uid".into(), uid)]))
    }

    fn group(gid: u32) -> Identity {
        let gid = OwnedVariant::try_from(Variant::from(gid)).unwrap();
        ("unix-group".into(), HashMap::from([("gid".into(), gid)]))
    }

    fn users() -> HashMap<u32, String> {
        HashMap::from([
            (0, "root".into()),
            (1000, "alice".into()),
            (1001, "bob".into()),
        ])
    }

    #[test]
    fn the_user_running_the_agent_is_preferred_when_polkit_lists_them() {
        let identities = [user(0), user(1001), user(1000)];
        assert_eq!(choose(&identities, 1000, &users()), Some("alice".into()));
    }

    #[test]
    fn otherwise_the_first_listed_user_is_used() {
        let identities = [user(1001), user(0)];
        assert_eq!(choose(&identities, 1000, &users()), Some("bob".into()));
    }

    #[test]
    fn groups_and_users_without_a_name_are_skipped() {
        let identities = [group(10), user(4242), user(0)];
        assert_eq!(choose(&identities, 1000, &users()), Some("root".into()));
    }

    #[test]
    fn nobody_to_authenticate_as_is_none() {
        assert_eq!(choose(&[], 1000, &users()), None);
        assert_eq!(choose(&[group(10), user(4242)], 1000, &users()), None);
    }

    #[test]
    fn an_identity_without_a_uid_is_skipped() {
        let broken: Identity = ("unix-user".into(), HashMap::new());
        assert_eq!(
            choose(&[broken, user(0)], 1000, &users()),
            Some("root".into())
        );
    }

    #[test]
    fn users_are_read_from_a_passwd_file() {
        let path = std::env::temp_dir().join(format!("sysdeck-auth-passwd-{}", std::process::id()));
        fs::write(
            &path,
            "root:x:0:0::/root:/bin/sh\nalice:x:1000:100::/home/alice:/bin/sh\n",
        )
        .unwrap();
        let users = load_users(&path);
        assert_eq!(users.get(&1000), Some(&"alice".to_owned()));
        assert_eq!(users.len(), 2);
    }

    #[test]
    fn a_missing_passwd_file_means_no_users() {
        assert!(load_users(Path::new("/nonexistent/passwd")).is_empty());
    }

    #[test]
    fn the_own_uid_is_the_one_that_owns_our_proc_entry() {
        let owner = fs::metadata("/proc/self").unwrap().uid();
        assert_eq!(own_uid(), owner);
    }
}
