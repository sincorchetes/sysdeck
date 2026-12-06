use super::*;

fn user(uid: u32, name: &str, gid: Option<u32>) -> User {
    User {
        uid,
        name: name.into(),
        full_name: String::new(),
        admin: false,
        locked: false,
        home: format!("/home/{name}"),
        shell: "/bin/sh".into(),
        last_login: None,
        gid,
    }
}

fn group(gid: u32, name: &str, members: &[&str]) -> Group {
    Group {
        gid,
        name: name.into(),
        members: members.iter().map(|m| (*m).to_owned()).collect(),
    }
}

#[test]
fn a_user_name_is_what_useradd_takes() {
    for good in ["ana", "_x", "a-b_c1", &"a".repeat(32)] {
        assert!(valid_name(good), "{good}");
    }
    for bad in [
        "",
        "Ana",
        "1a",
        "-a",
        "a b",
        "a:b",
        "a/b",
        "é",
        &"a".repeat(33),
        "a\n",
    ] {
        assert!(!valid_name(bad), "{bad:?}");
    }
}

#[test]
fn a_full_name_is_one_line_without_a_colon() {
    assert!(valid_full_name("Ana Pérez"));
    assert!(valid_full_name(""));
    for bad in ["a:b", "a\nb", "a\0b", &"x".repeat(MAX_TEXT + 1)] {
        assert!(!valid_full_name(bad), "{bad:?}");
    }
}

#[test]
fn the_groups_of_a_user_are_the_main_one_and_those_that_list_them() {
    let snapshot = Snapshot {
        users: vec![user(1000, "ana", Some(100)), user(1001, "bob", Some(100))],
        groups: vec![
            group(100, "users", &[]),
            group(10, "wheel", &["ana"]),
            group(20, "video", &["bob"]),
        ],
        me: 1000,
    };
    let names: Vec<_> = snapshot
        .groups_of(&snapshot.users[0])
        .iter()
        .map(|g| g.name.as_str())
        .collect();
    assert_eq!(names, ["users", "wheel"]);
    let users: Vec<_> = snapshot
        .primary_of(&snapshot.groups[0])
        .iter()
        .map(|u| u.name.as_str())
        .collect();
    assert_eq!(users, ["ana", "bob"]);
}

#[test]
fn root_and_names_in_use_are_taken() {
    let snapshot = Snapshot {
        users: vec![user(1000, "ana", None)],
        groups: vec![group(5, "video", &[])],
        me: 1000,
    };
    for taken in ["root", "ana", "video"] {
        assert!(snapshot.name_taken(taken), "{taken}");
    }
    assert!(!snapshot.name_taken("bob"));
}

#[test]
fn text_from_outside_is_cleaned_and_cut() {
    assert_eq!(clean("a\x1b[31mb"), "a?[31mb");
    assert_eq!(clean(&"x".repeat(500)).len(), MAX_TEXT);
}
