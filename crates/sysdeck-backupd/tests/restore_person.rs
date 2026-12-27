//! Whose a restore is: the user the bus says, and the group that is that user's own.

use std::fs;

use sysdeck_backupd::restore_parts::{People, Person, main_group_of};
use sysdeck_testutil::TempDir;

fn people() -> People {
    People {
        uids: 1000..2000,
        gids: 100..2000,
    }
}

#[test]
fn the_main_group_of_the_user_is_theirs_and_not_the_first_that_they_share() {
    // As on Debian: `users` (100) comes before the group of the user in what the bus lists.
    let groups = [4, 27, 100, 1000];
    assert_eq!(
        people().person(1000, &groups, Some(1000)),
        Some(Person {
            uid: 1000,
            gid: 1000
        })
    );
    assert_eq!(
        people().person(1000, &groups, None),
        Some(Person {
            uid: 1000,
            gid: 100
        }),
        "with no file of accounts it is the first, as it was"
    );
}

#[test]
fn a_main_group_is_believed_only_if_the_bus_lists_it_and_it_is_one_of_a_persons() {
    let first = Some(Person {
        uid: 1000,
        gid: 100,
    });
    assert_eq!(
        people().person(1000, &[100, 1000], Some(1500)),
        first,
        "the bus does not list it"
    );
    assert_eq!(
        people().person(1000, &[4, 100], Some(4)),
        first,
        "a group of the system"
    );
    assert_eq!(
        people().person(1000, &[4], Some(4)),
        None,
        "and no other group is one of a person's"
    );
    assert_eq!(
        people().person(999, &[1000], Some(1000)),
        None,
        "the user is one of the system"
    );
}

#[test]
fn the_main_group_is_read_from_the_file_of_accounts() {
    let dir = TempDir::new("backupd-accounts");
    let passwd = dir.path().join("passwd");
    fs::write(
        &passwd,
        "root:x:0:0:root:/root:/bin/sh\n\
         broken line\n\
         alice:x:1000:1000:Alice:/home/alice:/bin/sh\n\
         bob:x:1001:100::/home/bob:/bin/sh\n\
         short:x:1002\n\
         words:x:one:two::/:/bin/sh\n",
    )
    .unwrap();
    assert_eq!(main_group_of(&passwd, 0), Some(0));
    assert_eq!(main_group_of(&passwd, 1000), Some(1000));
    assert_eq!(main_group_of(&passwd, 1001), Some(100));
    assert_eq!(main_group_of(&passwd, 1002), None, "a line with no group");
    assert_eq!(main_group_of(&passwd, 4242), None, "not in the file");
    assert_eq!(main_group_of(&dir.path().join("gone"), 1000), None);
}
