use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::panel::tests::{item, snapshot, with};

fn screen(panel: &mut KeyringPanel, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(panel, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn before_there_is_anything_it_says_it_is_asking() {
    let mut panel = KeyringPanel::new();
    assert!(screen(&mut panel, 60, 4).contains("Asking the keyring"));
    panel.status = Load::Loading;
    assert!(screen(&mut panel, 60, 4).contains("Asking the keyring"));
}

#[test]
fn a_failure_is_said() {
    let mut panel = KeyringPanel::new();
    panel.status = Load::Failed("no service".into());
    assert!(screen(&mut panel, 70, 4).contains("could not be reached: no service"));
}

#[test]
fn each_state_of_the_vault_says_what_to_do() {
    let mut panel = with(Vault::Missing, vec![]);
    assert!(screen(&mut panel, 80, 4).contains("no keyring yet"));
    panel.status = Load::Ready(snapshot(Vault::Locked, vec![]));
    assert!(screen(&mut panel, 80, 4).contains("is locked"));
    panel.status = Load::Ready(snapshot(Vault::Unlocked, vec![]));
    assert!(screen(&mut panel, 80, 4).contains("is empty"));
}

#[test]
fn a_locked_keyring_shows_no_names() {
    let mut panel = with(Vault::Locked, vec![item("a", "bank", "password")]);
    assert!(!screen(&mut panel, 80, 6).contains("bank"));
}

#[test]
fn the_entries_show_their_name_kind_user_and_address() {
    let mut bank = item("a", "bank", "password");
    bank.attributes
        .insert("url".into(), "https://bank.example".into());
    let mut panel = with(Vault::Unlocked, vec![bank, item("b", "mail", "totp")]);
    let text = screen(&mut panel, 120, 6);
    assert!(text.contains("Name") && text.contains("Address"));
    assert!(text.contains("bank") && text.contains("password") && text.contains("ana"));
    assert!(text.contains("mail") && text.contains("totp"));
    assert!(text.contains("https://bank.example"), "{text}");
}

#[test]
fn the_cursor_is_marked_and_a_secret_is_nowhere() {
    let mut panel = with(Vault::Unlocked, vec![item("a", "bank", "password")]);
    let text = screen(&mut panel, 100, 4);
    assert!(text.contains("\u{25b8}"));
    assert!(!text.contains("s3cret"));
}

#[test]
fn a_one_time_entry_shows_its_code_with_a_bar_and_the_seconds_left() {
    let mut panel = with(Vault::Unlocked, vec![item("b", "mail", "totp")]);
    let id = panel.items()[0].id.clone();
    let mut state = snapshot(Vault::Unlocked, panel.items().to_vec());
    state.codes.insert(id, ("123456".into(), 20));
    panel.status = Load::Ready(state);
    let text = screen(&mut panel, 120, 4);
    assert!(text.contains("123456") && text.contains("20s"), "{text}");
    assert!(text.contains('\u{2588}') && text.contains('\u{2591}'));
}

#[test]
fn the_bar_empties_with_the_seconds() {
    assert_eq!(bar(30), "\u{2588}".repeat(8));
    assert_eq!(bar(0), "\u{2591}".repeat(8));
    let half = bar(15);
    assert_eq!(half.matches('\u{2588}').count(), 4);
    assert_eq!(half.chars().count(), 8);
    assert_eq!(bar(1).matches('\u{2588}').count(), 1);
    assert_eq!(bar(u32::MAX).chars().count(), 8);
}

#[test]
fn the_last_seconds_of_a_code_are_a_warning_and_the_rest_are_fine() {
    let mut state = snapshot(Vault::Unlocked, vec![]);
    state.codes.insert("a".into(), ("111111".into(), 5));
    state.codes.insert("b".into(), ("222222".into(), 6));
    assert_eq!(code(&state, "a").1, palette::warn());
    assert_eq!(code(&state, "b").1, palette::good());
    assert_eq!(code(&state, "c").0, "");
}

#[test]
fn the_line_below_says_what_is_going_on() {
    let mut panel = with(Vault::Unlocked, vec![item("a", "bank", "password")]);
    panel.notice = Some("it failed".into());
    assert!(screen(&mut panel, 80, 4).contains("it failed"));
    panel.notice = None;
    panel.info = Some("it worked".into());
    assert!(screen(&mut panel, 80, 4).contains("it worked"));
    panel.info = None;
    panel.pending = 1;
    assert!(screen(&mut panel, 80, 4).contains("Working"));
    panel.pending = 0;
    panel.deleting = panel.current().cloned();
    assert!(screen(&mut panel, 80, 4).contains("Delete bank?"));
}

#[test]
fn long_names_are_cut_with_an_ellipsis() {
    assert_eq!(fit("abc", 5), "abc  ");
    assert_eq!(fit("abcdefgh", 5), "abc\u{2026} ");
}

#[test]
fn nothing_is_said_to_be_going_on_when_nothing_is() {
    let mut panel = with(Vault::Unlocked, vec![item("a", "bank", "password")]);
    assert!(!screen(&mut panel, 80, 4).contains("Working"));
}

#[test]
fn a_name_as_long_as_the_column_is_cut_and_a_shorter_one_is_not() {
    assert_eq!(fit("abcde", 5), "abc\u{2026} ");
    assert_eq!(fit("abcd", 5), "abcd ");
}

#[test]
fn it_says_whether_the_password_of_the_login_opens_the_keyring() {
    let mut off = with(Vault::Unlocked, vec![item("a", "bank", "password")]);
    assert!(screen(&mut off, 120, 6).contains("Only the keyring's own password opens it"));
    let mut on = with(Vault::Unlocked, vec![item("a", "bank", "password")]);
    on.status = Load::Ready(Snapshot {
        login_slot: true,
        ..snapshot(Vault::Unlocked, vec![item("a", "bank", "password")])
    });
    assert!(screen(&mut on, 120, 6).contains("The password of your login opens the keyring"));
}
