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
            group(30, "audio", &["bob"]),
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
        text.contains("extraGroups = [ \"wheel\" \"audio\" ];"),
        "{text}"
    );
    assert!(!text.contains("video") && !text.contains("\"users\""));
}

#[test]
fn no_password_and_no_shell_are_written() {
    let snapshot = snapshot();
    let text = config(&snapshot, &snapshot.users[0], true).unwrap();
    assert!(!text.to_lowercase().contains("password") || text.contains("# "));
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
