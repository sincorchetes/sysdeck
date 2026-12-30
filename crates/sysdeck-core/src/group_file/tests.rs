use super::*;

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
        Person {
            name: "daemon".into(),
            uid: 1,
            gid: 1,
        },
    ]
}

const FILE: &str = "root:x:0:\nwheel:x:1:ana\ndialout:x:17:ana,bob\nplugdev:x:26:\nusers:x:100:\nbob:x:1001:\ndevs:x:1500:ana\n";

fn add(group: &str, user: &str) -> Edit {
    Edit::Add {
        group: group.into(),
        user: user.into(),
    }
}

fn remove(group: &str, user: &str) -> Edit {
    Edit::Remove {
        group: group.into(),
        user: user.into(),
    }
}

fn create(name: &str) -> Edit {
    Edit::Create { name: name.into() }
}

fn delete(name: &str) -> Edit {
    Edit::Delete { name: name.into() }
}

#[test]
fn a_member_is_added_and_removed_and_every_other_line_is_left_as_it_was() {
    let added = apply(FILE, &add("plugdev", "ana"), &people()).unwrap();
    assert_eq!(added, FILE.replace("plugdev:x:26:\n", "plugdev:x:26:ana\n"));
    let more = apply(FILE, &add("dialout", "ana"), &people());
    assert_eq!(more, Err(Refusal::AlreadyMember));
    let removed = apply(FILE, &remove("dialout", "ana"), &people()).unwrap();
    assert_eq!(
        removed,
        FILE.replace("dialout:x:17:ana,bob\n", "dialout:x:17:bob\n")
    );
    assert_eq!(
        apply(FILE, &remove("plugdev", "ana"), &people()),
        Err(Refusal::NotMember)
    );
}

#[test]
fn a_group_that_is_worth_root_is_never_changed_whatever_it_is_called_or_numbered() {
    for group in ["wheel", "root", "docker", "disk", "sudo", "shadow", "adm"] {
        let file = format!("{group}:x:4242:\n");
        assert_eq!(
            apply(&file, &add(group, "ana"), &people()),
            Err(Refusal::NotAllowed),
            "{group}"
        );
        assert_eq!(
            apply(&file, &remove(group, "ana"), &people()),
            Err(Refusal::NotAllowed),
            "{group}"
        );
    }
}

#[test]
fn the_groups_of_other_systems_and_of_sysdeck_that_are_worth_root_are_never_changed() {
    for group in [
        "libvirt",
        "polkitd",
        "incus",
        "incus-admin",
        "admin",
        "kmem",
        "sysdeck-group",
        "sysdeck-repo",
    ] {
        let file = format!("{group}:x:1500:\n");
        assert_eq!(
            apply(&file, &add(group, "ana"), &people()),
            Err(Refusal::NotAllowed),
            "{group}"
        );
        assert_eq!(
            apply("", &create(group), &people()),
            Err(Refusal::Name),
            "{group}"
        );
    }
}

#[test]
fn only_people_inside_the_range_of_people_can_be_members() {
    let mut people = people();
    for (name, uid) in [("nobody", 65534), ("dynamic", 61184), ("last", UID_MAX)] {
        people.push(Person {
            name: name.into(),
            uid,
            gid: uid,
        });
    }
    for user in ["nobody", "dynamic"] {
        assert_eq!(
            apply(FILE, &add("plugdev", user), &people),
            Err(Refusal::NoUser),
            "{user}"
        );
    }
    assert!(apply(FILE, &add("plugdev", "last"), &people).is_ok());
}

#[test]
fn a_system_group_that_is_not_on_the_list_is_not_changed_but_one_made_here_is() {
    let file = "mysystem:x:500:\nmade:x:1200:\n";
    assert_eq!(
        apply(file, &add("mysystem", "ana"), &people()),
        Err(Refusal::NotAllowed)
    );
    assert_eq!(
        apply(file, &add("made", "ana"), &people()).unwrap(),
        "mysystem:x:500:\nmade:x:1200:ana\n"
    );
}

#[test]
fn only_the_people_of_the_machine_can_be_members() {
    for user in ["daemon", "ghost", "", "a:b", "root"] {
        assert_eq!(
            apply(FILE, &add("plugdev", user), &people()),
            Err(Refusal::NoUser),
            "{user:?}"
        );
    }
}

#[test]
fn a_group_is_made_with_the_first_free_gid_from_one_thousand() {
    let made = apply(FILE, &create("team"), &people()).unwrap();
    assert!(made.ends_with("team:x:1000:\n"), "{made}");
    assert!(made.starts_with(FILE), "the rest is as it was");
    let nothing = apply("", &create("team"), &people()).unwrap();
    assert_eq!(nothing, "team:x:1000:\n");
    let unterminated = apply("root:x:0:", &create("team"), &people()).unwrap();
    assert_eq!(unterminated, "root:x:0:\nteam:x:1000:\n");
}

#[test]
fn a_gid_that_a_person_has_as_their_main_group_is_not_reused() {
    let mut people = people();
    people.push(Person {
        name: "cora".into(),
        uid: 1002,
        gid: 1000,
    });
    // 1000 is cora's main group (it is not in the file), 1001 and 1500 are taken.
    let made = apply(FILE, &create("team"), &people).unwrap();
    assert!(made.ends_with("team:x:1002:\n"), "{made}");
}
#[test]
fn a_name_that_cannot_be_a_group_is_refused() {
    for name in [
        "",
        "Team",
        "1team",
        "-t",
        "a b",
        "a:b",
        "root",
        "wheel",
        "docker",
        "bob",
        &"a".repeat(33),
    ] {
        assert_eq!(
            apply(FILE, &create(name), &people()),
            Err(Refusal::Name),
            "{name:?}"
        );
    }
    assert_eq!(
        apply(FILE, &create("devs"), &people()),
        Err(Refusal::Exists)
    );
}

#[test]
fn only_a_group_made_here_is_deleted_and_not_while_someone_has_it_as_theirs() {
    assert_eq!(
        apply(FILE, &delete("devs"), &people()).unwrap(),
        FILE.replace("devs:x:1500:ana\n", "")
    );
    assert_eq!(
        apply(FILE, &delete("dialout"), &people()),
        Err(Refusal::System)
    );
    assert_eq!(
        apply(FILE, &delete("wheel"), &people()),
        Err(Refusal::System)
    );
    assert_eq!(apply(FILE, &delete("bob"), &people()), Err(Refusal::InUse));
    assert_eq!(
        apply(FILE, &delete("nope"), &people()),
        Err(Refusal::Missing)
    );
}

#[test]
fn a_file_that_is_not_of_the_shape_is_not_touched() {
    for bad in ["root:x:0:\nbroken:x:abc:\n", "a:b:c\n", "a:x:1:u:extra\n"] {
        assert_eq!(
            apply(bad, &create("team"), &people()),
            Err(Refusal::Malformed),
            "{bad:?}"
        );
    }
    let twice = "devs:x:1500:\ndevs:x:1501:\n";
    assert_eq!(
        apply(twice, &add("devs", "ana"), &people()),
        Err(Refusal::Malformed)
    );
    assert!(
        apply("# a comment\n\nroot:x:0:\n", &create("team"), &people()).is_ok(),
        "lines that are not groups are kept"
    );
}

#[test]
fn the_file_and_a_group_are_bounded() {
    let big = format!("{}\n", "x".repeat(MAX_BYTES + 1));
    assert_eq!(apply(&big, &create("team"), &people()), Err(Refusal::Limit));
    let members: Vec<String> = (0..MAX_MEMBERS).map(|i| format!("u{i}")).collect();
    let full = format!("devs:x:1500:{}\n", members.join(","));
    assert_eq!(
        apply(&full, &add("devs", "ana"), &people()),
        Err(Refusal::Limit)
    );
}

#[test]
fn the_password_field_of_a_group_is_kept() {
    let file = "devs:!:1500:ana\n";
    assert_eq!(
        apply(file, &add("devs", "bob"), &people()).unwrap(),
        "devs:!:1500:ana,bob\n"
    );
}

#[test]
fn gshadow_follows_the_same_edits() {
    let file = "root:::\ndialout:!::ana,bob\ndevs:!::ana\n";
    assert_eq!(
        apply_gshadow(file, &create("team")).unwrap(),
        format!("{file}team:!::\n")
    );
    assert_eq!(
        apply_gshadow(file, &delete("devs")).unwrap(),
        "root:::\ndialout:!::ana,bob\n"
    );
    assert_eq!(
        apply_gshadow(file, &add("dialout", "cora")).unwrap(),
        "root:::\ndialout:!::ana,bob,cora\ndevs:!::ana\n"
    );
    assert_eq!(
        apply_gshadow(file, &remove("dialout", "ana")).unwrap(),
        "root:::\ndialout:!::bob\ndevs:!::ana\n"
    );
    assert_eq!(
        apply_gshadow(file, &add("nogshadowline", "ana")).unwrap(),
        file,
        "a group with no line there is left alone"
    );
    assert_eq!(apply_gshadow("", &create("a")).unwrap(), "a:!::\n");
}
