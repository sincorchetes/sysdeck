//! What the keys of the panel do to the key under the cursor: the boxes and the commands
//! they end in.

use super::{
    tests::{key, press, sent, two, type_in, with},
    *,
};
use crate::{
    model::Private,
    store::{Kind, Spec},
};

#[test]
fn g_opens_the_box_for_a_new_key_and_what_is_filled_in_is_sent() {
    let mut panel = two();
    assert!(!panel.captures_text());
    press(&mut panel, KeyCode::Char('g'));
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Char('g'));
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text());
    let [
        Command::Generate(Spec {
            name,
            kind,
            comment,
            ..
        }),
    ] = &sent(&mut panel)[..]
    else {
        panic!("a key was asked for");
    };
    assert_eq!((name.as_str(), *kind), ("id_ed25519", Kind::Ed25519));
    assert!(comment.contains('@'));
}

#[test]
fn a_name_that_is_taken_keeps_the_box_open() {
    let mut panel = with(vec![key("id_ed25519", Private::Open)]);
    press(&mut panel, KeyCode::Char('g'));
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn e_changes_the_comment_of_the_key_under_the_cursor() {
    let mut panel = two();
    press(&mut panel, KeyCode::Char('e'));
    type_in(&mut panel, "!");
    press(&mut panel, KeyCode::Enter);
    let [
        Command::SetComment {
            name,
            fingerprint,
            comment,
        },
    ] = &sent(&mut panel)[..]
    else {
        panic!("a comment was changed");
    };
    assert_eq!((name.as_str(), fingerprint.as_str()), ("one", "SHA256:one"));
    assert_eq!(comment, "one@host!");
}

#[test]
fn p_asks_for_the_current_passphrase_only_of_a_locked_key() {
    let mut panel = two();
    press(&mut panel, KeyCode::Char('p'));
    type_in(&mut panel, "new");
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "new");
    press(&mut panel, KeyCode::Enter);
    let [Command::ChangePassphrase { old, new, .. }] = &sent(&mut panel)[..] else {
        panic!("an open key: the first row is the new passphrase");
    };
    assert_eq!((old.as_str(), new.as_str()), ("", "new"));
    let mut locked = two();
    press(&mut locked, KeyCode::Char('j'));
    press(&mut locked, KeyCode::Char('p'));
    type_in(&mut locked, "old");
    press(&mut locked, KeyCode::Enter);
    let [Command::ChangePassphrase { old, new, .. }] = &sent(&mut locked)[..] else {
        panic!("empty and empty are the same");
    };
    assert_eq!((old.as_str(), new.as_str()), ("old", ""));
}

#[test]
fn there_is_no_passphrase_to_change_without_a_private_key() {
    let mut panel = with(vec![key("pub", Private::Missing)]);
    press(&mut panel, KeyCode::Char('p'));
    assert!(!panel.captures_text() && panel.notice.is_some());
}

#[test]
fn a_goes_to_the_agent_straight_when_open_and_asks_when_locked() {
    let mut panel = two();
    press(&mut panel, KeyCode::Char('a'));
    assert!(!panel.captures_text());
    let [
        Command::AddToAgent {
            name, passphrase, ..
        },
    ] = &sent(&mut panel)[..]
    else {
        panic!("an open key goes at once");
    };
    assert_eq!(name, "one");
    assert!(passphrase.is_empty());
    let mut locked = two();
    press(&mut locked, KeyCode::Char('j'));
    press(&mut locked, KeyCode::Char('a'));
    assert!(locked.captures_text());
    type_in(&mut locked, "pw");
    press(&mut locked, KeyCode::Enter);
    let [
        Command::AddToAgent {
            name, passphrase, ..
        },
    ] = &sent(&mut locked)[..]
    else {
        panic!("a locked key goes with its passphrase");
    };
    assert_eq!((name.as_str(), passphrase.as_str()), ("two", "pw"));
    let mut public = with(vec![key("pub", Private::Missing)]);
    press(&mut public, KeyCode::Char('a'));
    assert!(public.notice.is_some() && sent(&mut public).is_empty());
}

#[test]
fn u_takes_the_key_out_of_the_agent() {
    let mut panel = two();
    press(&mut panel, KeyCode::Char('u'));
    assert_eq!(
        sent(&mut panel),
        [Command::RemoveFromAgent {
            name: "one".into(),
            fingerprint: "SHA256:one".into()
        }]
    );
}
