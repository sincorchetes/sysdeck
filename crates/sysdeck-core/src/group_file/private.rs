//! Whether a group is the private group of a user: the one that user-private-group setups
//! (Fedora, with a umask of 002) give each account, with nobody else in it.
//!
//! A folder that its group may write is safe to put a file in only if that group is the owner
//! alone. The two files are untrusted: anything that is not exactly the shape of a line, or that
//! leaves a doubt (two accounts with the same uid, two groups with the same gid), says no.

/// The most of each file that is looked at.
pub const MAX_BYTES: usize = 1024 * 1024;

/// Whether `gid` is the main group of the account `owner` and nobody else belongs to it: no
/// other account has it as its main group (`passwd`), and `group` lists no member of it but the
/// owner. `passwd` and `group` are the texts of `/etc/passwd` and `/etc/group`.
pub fn is_private_group_of(passwd: &str, group: &str, owner: u32, gid: u32) -> bool {
    if passwd.len() > MAX_BYTES || group.len() > MAX_BYTES {
        return false;
    }
    let Some(owner_name) = owner_name(passwd, owner, gid) else {
        return false;
    };
    no_other_account_has_it(passwd, owner, gid) == Some(true)
        && only_the_owner_is_listed(group, &owner_name, gid)
}

/// The name of the account `owner`, if every line of that uid has `gid` as its main group.
fn owner_name(passwd: &str, owner: u32, gid: u32) -> Option<String> {
    let mut name = None;
    for line in lines(passwd) {
        let account = account(line)?;
        if account.uid != owner {
            continue;
        }
        if account.gid != gid || name.is_some_and(|seen| seen != account.name) {
            return None;
        }
        name = Some(account.name);
    }
    name.map(str::to_owned)
}

/// `Some(true)` if the whole file is made of lines and no account but `owner` has `gid`.
fn no_other_account_has_it(passwd: &str, owner: u32, gid: u32) -> Option<bool> {
    let mut alone = true;
    for line in lines(passwd) {
        let account = account(line)?;
        alone &= account.uid == owner || account.gid != gid;
    }
    Some(alone)
}

/// Whether the one group with `gid` lists nobody but `owner_name`, and the file is sound.
fn only_the_owner_is_listed(group: &str, owner_name: &str, gid: u32) -> bool {
    let mut found = 0u32;
    for line in lines(group) {
        let Some((id, members)) = group_line(line) else {
            return false;
        };
        if id == gid {
            found = found.saturating_add(1);
            if members.iter().any(|member| *member != owner_name) {
                return false;
            }
        }
    }
    found == 1
}

/// The lines of a file that are not blank.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| !line.trim().is_empty())
}

struct Account<'a> {
    name: &'a str,
    uid: u32,
    gid: u32,
}

/// A name that is not empty and is not a `+` or `-` entry of NIS, which pulls in lines that are
/// not in the file.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with(['+', '-'])
}

/// `name:x:uid:gid:...`, with a name and numbers that are numbers.
fn account(line: &str) -> Option<Account<'_>> {
    let mut fields = line.split(':');
    let name = fields.next().filter(|name| is_plain_name(name))?;
    fields.next()?;
    let uid = fields.next()?.parse().ok()?;
    let gid = fields.next()?.parse().ok()?;
    // The comment, the home and the shell: three more fields, no fewer, no more.
    (fields.count() == 3).then_some(Account { name, uid, gid })
}

/// `name:x:gid:member,member`, as the gid and the list of members.
fn group_line(line: &str) -> Option<(u32, Vec<&str>)> {
    let mut fields = line.split(':');
    fields.next().filter(|name| is_plain_name(name))?;
    fields.next()?;
    let gid = fields.next()?.parse().ok()?;
    let members = fields.next()?;
    fields
        .next()
        .is_none()
        .then(|| (gid, members.split(',').filter(|m| !m.is_empty()).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/sh\n\
        alice:x:1000:1000::/home/alice:/bin/zsh\n\
        bob:x:1001:1001::/home/bob:/bin/zsh\n";
    const GROUP: &str = "root:x:0:\nalice:x:1000:\nbob:x:1001:\nusers:x:100:alice,bob\n";

    fn private(passwd: &str, group: &str, owner: u32, gid: u32) -> bool {
        is_private_group_of(passwd, group, owner, gid)
    }

    #[test]
    fn a_group_of_the_owner_alone_is_private_whether_it_lists_them_or_nobody() {
        assert!(private(PASSWD, GROUP, 1000, 1000));
        assert!(private(PASSWD, "alice:x:1000:alice\n", 1000, 1000));
        assert!(private(PASSWD, GROUP, 0, 0));
    }

    #[test]
    fn a_shared_group_is_not_private() {
        let passwd = "alice:x:1000:100::/h:/bin/sh\nbob:x:1001:100::/h:/bin/sh\n";
        assert!(!private(passwd, "users:x:100:\n", 1000, 100));
        assert!(!private(PASSWD, GROUP, 1000, 100));
    }

    #[test]
    fn another_member_listed_in_the_group_file_makes_it_not_private() {
        assert!(!private(PASSWD, "alice:x:1000:bob\n", 1000, 1000));
        assert!(!private(PASSWD, "alice:x:1000:alice,bob\n", 1000, 1000));
        assert!(!private(PASSWD, "alice:x:1000:mallory\n", 1000, 1000));
    }

    #[test]
    fn another_account_with_the_group_as_its_main_group_makes_it_not_private() {
        let passwd = format!("{PASSWD}mallory:x:1002:1000::/h:/bin/sh\n");
        assert!(!private(&passwd, GROUP, 1000, 1000));
    }

    #[test]
    fn the_group_must_be_the_main_group_of_the_owner() {
        assert!(!private(PASSWD, "bob:x:1001:\n", 1000, 1001));
        assert!(
            !private(PASSWD, GROUP, 4242, 1000),
            "an owner with no account"
        );
    }

    #[test]
    fn a_group_that_is_missing_or_listed_twice_is_not_private() {
        assert!(!private(PASSWD, "bob:x:1001:\n", 1000, 1000));
        assert!(!private(
            PASSWD,
            "alice:x:1000:\nalice2:x:1000:\n",
            1000,
            1000
        ));
    }

    #[test]
    fn two_accounts_with_one_uid_must_agree() {
        let twice = "alice:x:1000:1000::/h:/bin/sh\nalice:x:1000:100::/h:/bin/sh\n";
        assert!(!private(twice, GROUP, 1000, 1000));
        let renamed = "alice:x:1000:1000::/h:/bin/sh\nmallory:x:1000:1000::/h:/bin/sh\n";
        assert!(!private(renamed, GROUP, 1000, 1000));
    }

    #[test]
    fn hostile_files_say_no() {
        let bad_lines = [
            "alice:x:1000:1000\n",
            "alice:x:1000:1000::/h:/bin/sh:extra\n",
            "alice:x:one:1000::/h:/bin/sh\n",
            "+::::::\n",
            "+@staff:x:1:1::/h:/bin/sh\n",
            "-bob:x:1:1::/h:/bin/sh\n",
            ":x:1000:1000::/h:/bin/sh\n",
        ];
        for line in bad_lines {
            let passwd = format!("{PASSWD}{line}");
            assert!(!private(&passwd, GROUP, 1000, 1000), "{line:?}");
        }
        let bad_groups = [
            "alice:x:1000\n",
            "alice:x:1000::\n",
            "+:::\n",
            "+::0:\n",
            "-x:x:7:\n",
            ":x:5:\n",
            "g:x:y:\n",
        ];
        for line in bad_groups {
            let group = format!("{GROUP}{line}");
            assert!(!private(PASSWD, &group, 1000, 1000), "{line:?}");
        }
    }

    #[test]
    fn a_file_over_the_bound_is_not_looked_at_whichever_it_is() {
        // Sound files that are one byte too long: only the length says no.
        let long = |text: &str| format!("{text}{}", "\n".repeat(MAX_BYTES + 1 - text.len()));
        assert!(!private(&long(PASSWD), GROUP, 1000, 1000));
        assert!(!private(PASSWD, &long(GROUP), 1000, 1000));
        assert!(!private(&long(PASSWD), &long(GROUP), 1000, 1000));
    }

    #[test]
    fn a_file_of_exactly_the_bound_is_looked_at() {
        let full = |text: &str| format!("{text}{}", "\n".repeat(MAX_BYTES - text.len()));
        assert_eq!(full(PASSWD).len(), MAX_BYTES);
        assert!(private(&full(PASSWD), GROUP, 1000, 1000));
        assert!(private(PASSWD, &full(GROUP), 1000, 1000));
        assert!(private(&full(PASSWD), &full(GROUP), 1000, 1000));
    }

    #[test]
    fn the_bound_is_one_mebibyte() {
        assert_eq!(MAX_BYTES, 1_048_576);
    }

    #[test]
    fn blank_lines_are_ignored() {
        assert!(private(
            &format!("\n{PASSWD}\n"),
            &format!("\n{GROUP}\n"),
            1000,
            1000
        ));
    }
}
