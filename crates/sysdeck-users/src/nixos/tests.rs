use super::*;
use crate::model::Group;

fn user(gid: u32) -> User {
    User {
        uid: 1001,
        name: "bob".into(),
        full_name: "Bob \"B\" Smith".into(),
        admin: true,
        locked: false,
        home: "/home/bob".into(),
        shell: "/bin/sh".into(),
        last_login: None,
        gid: Some(gid),
    }
}

fn snapshot() -> Snapshot {
    let group = |gid, name: &str, members: &[&str]| Group {
        gid,
        name: name.into(),
        members: members.iter().map(|m| (*m).to_owned()).collect(),
    };
    Snapshot {
        users: vec![user(100)],
        groups: vec![
            group(100, "users", &[]),
            group(10, "wheel", &["bob"]),
            group(20, "video", &["ana"]),
            group(30, "dialout", &["bob"]),
        ],
        me: 1000,
    }
}

#[test]
fn a_user_is_written_with_their_name_and_their_extra_groups() {
    let snapshot = snapshot();
    let text = config(&snapshot, &snapshot.users[0], true).unwrap();
    assert!(text.contains("users.users.bob = {"), "{text}");
    assert!(text.contains("isNormalUser = true;"));
    assert!(text.contains("description = \"Bob \\\"B\\\" Smith\";"));
    assert!(
        text.contains("extraGroups = [ \"wheel\" \"dialout\" ];"),
        "{text}"
    );
    assert!(!text.contains("video") && !text.contains("\"users\""));
}

#[test]
fn no_password_and_no_shell_are_written() {
    let snapshot = snapshot();
    let text = config(&snapshot, &snapshot.users[0], true).unwrap();
    assert!(
        text.lines()
            .filter(|l| !l.starts_with('#'))
            .all(|l| !l.to_lowercase().contains("password"))
    );
    assert!(!text.contains("shell") && !text.contains("/bin/sh"));
}

#[test]
fn a_machine_that_is_not_declarative_has_nothing_to_show() {
    let snapshot = snapshot();
    assert_eq!(config(&snapshot, &snapshot.users[0], false), None);
}

#[test]
fn a_hostile_name_cannot_leave_its_quotes() {
    let mut snapshot = snapshot();
    snapshot.users[0].name = "x\" = 1; evil = \"y".into();
    let text = config(&snapshot, &snapshot.users[0], true).unwrap();
    assert!(text.contains(r#""x\" = 1; evil = \"y""#), "{text}");
}

#[test]
fn a_new_user_is_suggested_with_wheel_only_when_an_administrator() {
    let plain = suggestion("cora", "Cora Díaz", false);
    assert!(plain.contains("users.users.cora = {"), "{plain}");
    assert!(plain.contains("description = \"Cora Díaz\";"));
    assert!(!plain.contains("extraGroups"));
    assert!(suggestion("cora", "", true).contains("extraGroups = [ \"wheel\" ];"));
    assert!(!suggestion("cora", "", false).contains("description"));
}

#[test]
fn a_suggestion_says_what_to_do_and_that_the_password_is_not_in_it() {
    let text = suggestion("cora", "", false);
    assert!(text.contains("# A new user. Add it to configuration.nix and rebuild"));
    assert!(text.contains("# The password is not written"));
}

#[test]
fn only_a_changeable_group_is_written_and_privileged_ones_are_left_out() {
    let snapshot = snapshot();
    assert_eq!(group_config(&snapshot.groups[1], true), None, "wheel");
    assert_eq!(group_config(&snapshot.groups[3], false), None, "not NixOS");
    let dialout = group_config(&snapshot.groups[3], true).unwrap();
    assert!(
        dialout.contains("users.groups.dialout = { members = [ \"bob\" ]; };"),
        "{dialout}"
    );
    let empty = group_suggestion("music", &[]);
    assert!(empty.contains("users.groups.music = {  };"), "{empty}");
}
