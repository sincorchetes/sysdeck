//! The number of a group, from `/etc/group`: the groups of the services are made there by
//! sysusers. Read by hand, with no call into the C library.

/// `/etc/group` is read up to this size.
pub const MOST_BYTES: usize = 4 * 1024 * 1024;

/// The gid of the group called `name` in the text of `/etc/group` (`name:x:gid:members`).
pub fn gid_of(groups: &str, name: &str) -> Option<u32> {
    groups.lines().find_map(|line| {
        let mut fields = line.split(':');
        if fields.next()? != name {
            return None;
        }
        let gid = fields.nth(1)?;
        let plain = !gid.is_empty() && gid.bytes().all(|b| b.is_ascii_digit());
        plain.then(|| gid.parse().ok())?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUPS: &str = "root:x:0:\nwheel:x:1:ana,luis\nsysdeck-group:x:978:\nbad:x:+5:\n\
                          short:x\nempty:x::\nsysdeck-net:!:4294967295:\nhuge:x:4294967296:\n";

    #[test]
    fn a_group_is_found_by_its_whole_name() {
        assert_eq!(gid_of(GROUPS, "root"), Some(0));
        assert_eq!(gid_of(GROUPS, "wheel"), Some(1));
        assert_eq!(gid_of(GROUPS, "sysdeck-group"), Some(978));
        assert_eq!(gid_of(GROUPS, "sysdeck-net"), Some(u32::MAX));
        for name in ["sysdeck", "sysdeck-groupd", "x", "978", "", "ana"] {
            assert_eq!(gid_of(GROUPS, name), None, "{name:?}");
        }
    }

    #[test]
    fn a_line_with_no_number_gives_none() {
        for name in ["bad", "short", "empty", "huge"] {
            assert_eq!(gid_of(GROUPS, name), None, "{name}");
        }
    }

    #[test]
    fn the_first_line_of_a_name_is_the_one() {
        assert_eq!(gid_of("a:x:1:\na:x:2:\n", "a"), Some(1));
    }
}
