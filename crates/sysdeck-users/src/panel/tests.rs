use std::sync::Arc;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    accounts::Trouble,
    job::tests_support::Fake,
    model::{Group, User},
};

fn user(uid: u32, name: &str, admin: bool) -> User {
    User {
        uid,
        name: name.into(),
        full_name: format!("{name} Full"),
        admin,
        locked: false,
        home: format!("/home/{name}"),
        shell: "/bin/sh".into(),
        last_login: Some(1_700_000_000),
        gid: Some(100),
    }
}

fn group(gid: u32, name: &str, members: &[&str]) -> Group {
    Group {
        gid,
        name: name.into(),
        members: members.iter().map(|m| (*m).to_owned()).collect(),
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        users: vec![user(1000, "ana", true), user(1001, "bob", false)],
        groups: vec![group(100, "users", &[]), group(10, "wheel", &["ana"])],
        me: 1000,
    }
}

pub(super) fn panel() -> UsersPanel {
    let mut panel = UsersPanel::with(Arc::new(Fake::default()));
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    panel
}

fn press(panel: &mut UsersPanel, c: char) {
    panel.handle_key(KeyCode::Char(c), Focus::Work);
}

fn key(panel: &mut UsersPanel, code: KeyCode) {
    panel.handle_key(code, Focus::Work);
}

fn type_in(panel: &mut UsersPanel, text: &str) {
    text.chars().for_each(|c| press(panel, c));
}

fn sent(panel: &mut UsersPanel) -> Vec<Action> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

fn screen(panel: &mut UsersPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

#[test]
fn the_people_come_first_and_then_the_groups() {
    let panel = panel();
    let keys: Vec<Key> = panel.rows().iter().map(Row::key).collect();
    assert_eq!(
        keys,
        [
            Key::User(1000),
            Key::User(1001),
            Key::Group(100),
            Key::Group(10)
        ]
    );
}

#[test]
fn the_cursor_stays_on_what_it_was_on_when_the_list_changes() {
    let mut panel = panel();
    press(&mut panel, 'j');
    assert_eq!(panel.selected, Some(Key::User(1001)));
    let mut changed = snapshot();
    changed.users.insert(0, user(999, "zed", false));
    panel.apply(Box::new(Message::Snapshot(Ok(changed))));
    assert_eq!(panel.cursor(), 2, "still on bob");
    let mut gone = snapshot();
    gone.users.remove(1);
    panel.apply(Box::new(Message::Snapshot(Ok(gone))));
    assert_eq!(panel.cursor(), 0, "bob is gone: the first");
}

#[test]
fn a_new_user_is_checked_asked_and_only_then_made() {
    let mut panel = panel();
    press(&mut panel, 'n');
    assert!(panel.captures_text());
    // Nothing typed: the name is not valid.
    key(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel).contains("A name has lowercase letters"));
    type_in(&mut panel, "bob");
    key(&mut panel, KeyCode::Enter);
    assert!(
        screen(&mut panel).contains("already used"),
        "a name that exists"
    );
    for _ in 0..3 {
        key(&mut panel, KeyCode::Backspace);
    }
    type_in(&mut panel, "cora");
    key(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel).contains("Make the user cora?"));
    press(&mut panel, 'n');
    assert!(sent(&mut panel).is_empty(), "any other key is a no");
    key(&mut panel, KeyCode::Enter);
    press(&mut panel, 'y');
    assert_eq!(
        sent(&mut panel),
        [Action::Create {
            name: "cora".into(),
            full_name: String::new(),
            admin: false
        }]
    );
    assert!(!panel.captures_text());
}

#[test]
fn a_user_can_be_made_an_administrator_with_a_full_name() {
    let mut panel = panel();
    press(&mut panel, 'n');
    type_in(&mut panel, "cora");
    key(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "Cora Díaz");
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::Right);
    key(&mut panel, KeyCode::Enter);
    assert!(screen(&mut panel).contains("an administrator"));
    press(&mut panel, 'y');
    assert_eq!(
        sent(&mut panel),
        [Action::Create {
            name: "cora".into(),
            full_name: "Cora Díaz".into(),
            admin: true
        }]
    );
}

#[test]
fn escape_closes_the_form_and_sends_nothing() {
    let mut panel = panel();
    press(&mut panel, 'n');
    type_in(&mut panel, "cora");
    key(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}

#[test]
fn a_user_is_deleted_only_after_their_name_is_typed() {
    let mut panel = panel();
    press(&mut panel, 'j');
    press(&mut panel, 'x');
    assert!(panel.captures_text());
    assert!(screen(&mut panel).contains("Type bob to delete the user"));
    type_in(&mut panel, "bo");
    key(&mut panel, KeyCode::Enter);
    assert!(
        sent(&mut panel).is_empty(),
        "the wrong name deletes nothing"
    );
    assert!(
        panel
            .notice
            .as_ref()
            .unwrap()
            .0
            .contains("nothing was deleted")
    );
    press(&mut panel, 'x');
    type_in(&mut panel, "bob");
    key(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::Delete {
            uid: 1001,
            remove_files: false
        }]
    );
}

#[test]
fn a_capital_x_says_that_the_files_go_too_and_asks_the_same() {
    let mut panel = panel();
    press(&mut panel, 'j');
    press(&mut panel, 'X');
    assert!(screen(&mut panel).contains("AND everything in /home/bob"));
    type_in(&mut panel, "bob");
    key(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Action::Delete {
            uid: 1001,
            remove_files: true
        }]
    );
}

#[test]
fn the_account_in_use_and_a_group_are_never_offered_for_deleting() {
    let mut panel = panel();
    press(&mut panel, 'x');
    assert!(!panel.captures_text(), "ana is who runs sysdeck");
    assert!(
        panel
            .notice
            .as_ref()
            .unwrap()
            .0
            .contains("cannot delete the account you are using")
    );
    key(&mut panel, KeyCode::End);
    press(&mut panel, 'x');
    assert!(!panel.captures_text());
    assert!(
        panel
            .notice
            .as_ref()
            .unwrap()
            .0
            .contains("Only a user can be deleted")
    );
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_list_and_the_detail_are_drawn() {
    let mut panel = panel();
    let text = screen(&mut panel);
    for wanted in [
        "People (2)",
        "Groups (2)",
        "ana",
        "1000",
        "[admin]",
        "[you]",
        "bob",
        "wheel",
        "Full name",
        "ana Full",
        "/home/ana",
        "Last login",
        "Groups",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
    key(&mut panel, KeyCode::End);
    let text = screen(&mut panel);
    assert!(
        text.contains("Members") && text.contains("Main group of"),
        "{text}"
    );
}

#[test]
fn a_service_that_is_missing_and_a_change_that_fails_are_told() {
    let mut panel = panel();
    panel.apply(Box::new(Message::Done(Err(Trouble::Other(
        "refused".into(),
    )))));
    assert!(screen(&mut panel).contains("The system said: refused"));
    panel.apply(Box::new(Message::Snapshot(Err(Trouble::NoService))));
    assert!(screen(&mut panel).contains("AccountsService"));
}

#[test]
fn on_a_declarative_machine_the_user_under_the_cursor_is_shown_as_configuration() {
    let mut panel = panel();
    assert_eq!(panel.nixos(), None);
    panel.declarative = true;
    let text = panel.nixos().unwrap();
    assert!(text.contains("users.users.ana = {"), "{text}");
    key(&mut panel, KeyCode::End);
    assert_eq!(panel.nixos(), None, "a group has none");
}

#[test]
fn nothing_works_with_the_sidebar_focus_or_before_the_first_reading() {
    let mut empty = UsersPanel::with(Arc::new(Fake::default()));
    press(&mut empty, 'n');
    assert!(!empty.captures_text(), "nothing to base a new name on yet");
    let mut panel = panel();
    assert!(
        panel
            .handle_key(KeyCode::Char('n'), Focus::Sidebar)
            .is_empty()
    );
    assert!(!panel.captures_text());
}

fn declarative() -> UsersPanel {
    let mut panel = panel();
    panel.declarative = true;
    panel
}

#[test]
fn on_nixos_a_new_user_is_suggested_and_nothing_is_made() {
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
    assert!(sent(&mut panel).is_empty(), "no account is made");
    assert!(panel.notice.as_ref().unwrap().0.contains("Press #"));
    let text = panel.nixos().unwrap();
    assert!(text.contains("users.users.cora = {"), "{text}");
    assert!(text.contains("description = \"Cora Díaz\";"));
    assert!(
        text.contains("extraGroups = [ \"wheel\" ];"),
        "an administrator"
    );
}

#[test]
fn the_suggestion_goes_when_another_key_is_pressed() {
    let mut panel = declarative();
    press(&mut panel, 'n');
    type_in(&mut panel, "cora");
    key(&mut panel, KeyCode::Enter);
    press(&mut panel, 'y');
    assert!(panel.nixos().unwrap().contains("users.users.cora"));
    press(&mut panel, 'j');
    let now = panel.nixos().unwrap();
    assert!(
        now.contains("users.users.bob"),
        "the user under the cursor again: {now}"
    );
}

#[test]
fn on_nixos_nothing_is_deleted_and_the_way_is_told() {
    let mut panel = declarative();
    press(&mut panel, 'j');
    press(&mut panel, 'x');
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
    let said = &panel.notice.as_ref().unwrap().0;
    assert!(
        said.contains("removing users.users.bob from configuration.nix"),
        "{said}"
    );
    press(&mut panel, 'X');
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}

#[test]
fn off_nixos_the_user_is_still_made_and_deleted_by_the_service() {
    let mut panel = panel();
    assert!(!panel.declarative);
    press(&mut panel, 'n');
    type_in(&mut panel, "cora");
    key(&mut panel, KeyCode::Enter);
    press(&mut panel, 'y');
    assert_eq!(sent(&mut panel).len(), 1);
    assert_eq!(panel.suggestion, None);
}
