//! Group creation, deletion, membership editing and NixOS declarative suggestions in the Users
//! panel.

use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

use super::{
    tests::{declarative, group, key, panel, press, screen, sent, snapshot, type_in},
    *,
};

fn panel_with_groups() -> UsersPanel {
    let mut panel = panel();
    let mut snap = snapshot();
    snap.groups.push(group(29, "dialout", &["ana"]));
    snap.groups.push(group(1002, "music", &["bob"]));
    snap.groups.push(group(1003, "primary", &[]));
    snap.users[1].gid = Some(1003);
    panel.apply(Box::new(Message::Snapshot(Ok(snap))));
    panel
}

#[test]
fn a_new_group_is_checked_against_privileged_and_taken_names_before_creating() {
    let mut panel = panel();
    press(&mut panel, 'g');
    assert!(panel.captures_text());
    type_in(&mut panel, "docker");
    key(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel).contains("privileged or system group"));
    for _ in 0..6 {
        key(&mut panel, KeyCode::Backspace);
    }
    type_in(&mut panel, "sysdeck-power");
    key(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel).contains("privileged or system group"));
    for _ in 0..13 {
        key(&mut panel, KeyCode::Backspace);
    }
    type_in(&mut panel, "ana");
    key(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel).contains("already used"));
    for _ in 0..3 {
        key(&mut panel, KeyCode::Backspace);
    }
    type_in(&mut panel, "music");
    key(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel).contains("Make the group music?"));
    press(&mut panel, 'y');
    assert_eq!(
        sent(&mut panel),
        [Action::CreateGroup {
            name: "music".into()
        }]
    );
}

#[test]
fn a_user_created_group_is_deleted_only_after_typing_its_name_and_when_unused() {
    let mut panel = panel_with_groups();
    // Rows: ana(0), bob(1), users(2), wheel(3), dialout(4), music(5), primary(6)
    for _ in 0..5 {
        press(&mut panel, 'j');
    }
    press(&mut panel, 'X');
    assert!(!panel.captures_text());
    assert!(panel.notice.as_ref().unwrap().0.contains("no home folder"));

    press(&mut panel, 'x');
    assert!(panel.captures_text());
    assert!(screen(&mut panel).contains("Type music to delete the group"));
    type_in(&mut panel, "music");
    key(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::DeleteGroup {
            name: "music".into()
        }]
    );

    // primary(6) is bob's main group, so it cannot be deleted.
    press(&mut panel, 'j');
    press(&mut panel, 'x');
    assert!(!panel.captures_text());
    assert!(panel.notice.as_ref().unwrap().0.contains("main group"));
}

#[test]
fn group_members_are_toggled_on_ordinary_and_custom_groups_never_on_privileged_ones() {
    let mut panel = panel_with_groups();
    // Cursor starts on a user: `m` explains to pick a group.
    press(&mut panel, 'm');
    assert!(!panel.captures_text());
    assert!(
        panel
            .notice
            .as_ref()
            .unwrap()
            .0
            .contains("cursor to a group")
    );

    // Move to wheel (index 3): privileged, refused.
    for _ in 0..3 {
        press(&mut panel, 'j');
    }
    press(&mut panel, 'm');
    assert!(!panel.captures_text());
    assert!(
        panel
            .notice
            .as_ref()
            .unwrap()
            .0
            .contains("privileged groups")
    );

    // Move to dialout (index 4, members = ["ana"]): toggle ana off and bob on.
    press(&mut panel, 'j');
    press(&mut panel, 'm');
    assert!(panel.captures_text());
    key(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel).contains("Change at least one member"));
    press(&mut panel, ' '); // toggle ana off
    key(&mut panel, KeyCode::Tab);
    press(&mut panel, ' '); // toggle bob on
    key(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel).contains("Save the members of dialout?"));
    press(&mut panel, 'y');
    assert_eq!(
        sent(&mut panel),
        [Action::Members {
            group: "dialout".into(),
            add: vec!["bob".into()],
            remove: vec!["ana".into()],
        }]
    );
}

#[test]
fn on_a_declarative_machine_users_and_changeable_groups_are_shown_as_configuration() {
    let mut panel = panel();
    assert_eq!(panel.nixos(), None);
    panel.declarative = true;
    let text = panel.nixos().unwrap();
    assert!(text.contains("users.users.ana = {"), "{text}");
    // Move to `users` (ordinary group, changeable): shown.
    press(&mut panel, 'j');
    press(&mut panel, 'j');
    assert!(panel.nixos().unwrap().contains("users.groups.users"));
    // Move to `wheel` (privileged): None.
    key(&mut panel, KeyCode::End);
    assert_eq!(panel.nixos(), None, "wheel is not a custom group");
}

#[test]
fn on_nixos_a_new_user_is_suggested_and_goes_when_another_key_is_pressed() {
    let mut panel = declarative();
    press(&mut panel, 'n');
    type_in(&mut panel, "cora");
    key(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "Cora Díaz");
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::Right);
    key(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel).contains("Show the lines"));
    press(&mut panel, 'y');
    assert!(sent(&mut panel).is_empty());
    let text = panel.nixos().unwrap();
    assert!(text.contains("users.users.cora = {"), "{text}");
    assert!(text.contains("extraGroups = [ \"wheel\" ];"));
    press(&mut panel, 'j');
    assert!(panel.nixos().unwrap().contains("users.users.bob"));
}

#[test]
fn on_nixos_group_changes_suggest_configuration_and_call_no_service() {
    let mut panel = panel_with_groups();
    panel.declarative = true;
    press(&mut panel, 'g');
    type_in(&mut panel, "video_edit");
    key(&mut panel, KeyCode::Enter);
    press(&mut panel, 'y');
    assert!(sent(&mut panel).is_empty());
    assert!(panel.nixos().unwrap().contains("users.groups.video_edit"));

    // Move to dialout (index 4) and toggle bob on -> suggests NixOS members.
    for _ in 0..4 {
        press(&mut panel, 'j');
    }
    press(&mut panel, 'm');
    key(&mut panel, KeyCode::Tab);
    press(&mut panel, ' ');
    key(&mut panel, KeyCode::Enter);
    press(&mut panel, 'y');
    assert!(sent(&mut panel).is_empty());
    let nix = panel.nixos().unwrap();
    assert!(
        nix.contains("users.groups.dialout = { members = [ \"ana\" \"bob\" ]; };"),
        "{nix}"
    );

    // Move to music (index 5) and press x -> explains how to remove from configuration.nix.
    press(&mut panel, 'j');
    press(&mut panel, 'x');
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
    assert!(
        panel
            .notice
            .as_ref()
            .unwrap()
            .0
            .contains("removing users.groups.music from configuration.nix")
    );
}

#[test]
fn on_nixos_deleting_a_user_tells_the_declarative_way() {
    let mut panel = declarative();
    press(&mut panel, 'j');
    press(&mut panel, 'x');
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
    assert!(
        panel
            .notice
            .as_ref()
            .unwrap()
            .0
            .contains("removing users.users.bob from configuration.nix")
    );
    press(&mut panel, 'X');
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}
