//! Groups that reach the sessions of others, and the private group of a person, are not given
//! members (finding A-19 and A-64 of the audit of 2026-12-29).

use super::*;

const FILE: &str =
    "input:x:104:\nvideo:x:39:\naudio:x:29:\nusers:x:100:\nbob:x:1001:\nteam:x:1500:\n";

fn people() -> Vec<Person> {
    vec![
        Person {
            name: "ana".into(),
            uid: 1000,
            gid: 100,
        },
        Person {
            name: "bob".into(),
            uid: 1001,
            gid: 1001,
        },
    ]
}

fn add(group: &str, user: &str) -> Edit {
    Edit::Add {
        group: group.into(),
        user: user.into(),
    }
}

#[test]
fn the_groups_of_the_keys_the_screens_and_the_sound_of_others_get_no_member() {
    for group in ["input", "video", "audio"] {
        assert!(!changeable(group, 104), "{group}");
        assert_eq!(
            apply(FILE, &add(group, "ana"), &people()),
            Err(Refusal::NotAllowed),
            "{group}"
        );
    }
    for group in ["lpadmin", "netdev", "wireshark", "ssl-cert"] {
        assert!(is_powerful(group), "{group}");
    }
}

#[test]
fn nobody_is_put_in_the_private_group_of_another_and_a_shared_one_takes_them() {
    assert_eq!(
        apply(FILE, &add("bob", "ana"), &people()),
        Err(Refusal::NotAllowed)
    );
    // `users` is the main group of ana, and of many: not private.
    let users = apply(FILE, &add("users", "bob"), &people()).unwrap();
    assert!(users.contains("users:x:100:bob\n"), "{users}");
    let team = apply(FILE, &add("team", "bob"), &people()).unwrap();
    assert!(team.contains("team:x:1500:bob\n"), "{team}");
}

#[test]
fn someone_put_in_a_private_group_by_hand_can_still_be_taken_out() {
    let file = FILE.replace("bob:x:1001:\n", "bob:x:1001:ana\n");
    let remove = Edit::Remove {
        group: "bob".into(),
        user: "ana".into(),
    };
    let out = apply(&file, &remove, &people()).unwrap();
    assert!(out.contains("bob:x:1001:\n"), "{out}");
}
