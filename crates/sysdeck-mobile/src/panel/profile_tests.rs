//! The keys that make, change and delete profiles.

use sysdeck_core::gsm_profile::GsmProfile;

use super::{
    profile::{APN, HOME_ONLY, NAME, NUMBER, PIN, USERNAME},
    tests::{modem, press, profile, ready, sent, typed},
    *,
};
use crate::model::LinkState;

fn panel() -> MobilePanel {
    ready(
        vec![modem("m0", LinkState::Disconnected, Lock::None)],
        vec![profile("alpha")],
    )
}

fn loaded(panel: &mut MobilePanel, apn: &str) {
    let found = GsmProfile {
        name: "alpha".into(),
        apn: apn.into(),
        username: "u".into(),
        password: None,
        pin: None,
        home_only: true,
        number: String::new(),
    };
    panel.apply(Box::new(Message::Loaded(Ok(Box::new(found)))));
}

#[test]
fn n_opens_the_form_and_it_takes_every_key_while_open() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n')]);
    assert!(panel.profile_form.is_some() && panel.captures_text());
    typed(&mut panel, "jk");
    assert!(panel.profile_form.is_some());
    press(&mut panel, &[KeyCode::Esc]);
    assert!(panel.profile_form.is_none() && sent(&mut panel).is_empty());
}

#[test]
fn a_filled_form_makes_the_profile_after_a_yes_and_an_empty_secret_is_none() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n')]);
    typed(&mut panel, "Orange");
    press(&mut panel, &[KeyCode::Tab]);
    typed(&mut panel, "orange.es");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "1234");
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    assert!(panel.profile_form.is_none());
    let commands = sent(&mut panel);
    let [Command::Create { profile }] = &commands[..] else {
        panic!("expected one profile: {commands:?}");
    };
    assert_eq!(
        (profile.name.as_str(), profile.apn.as_str()),
        ("Orange", "orange.es")
    );
    assert_eq!(
        (profile.password.as_deref(), profile.pin.as_deref()),
        (None, Some("1234"))
    );
    assert!(!profile.home_only);
}

#[test]
fn what_is_wrong_is_said_in_the_form_and_the_cursor_goes_to_it() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n'), KeyCode::Enter]);
    assert_eq!(
        panel.profile_form.as_ref().unwrap().form.focus_row(),
        NAME,
        "no name"
    );
    typed(&mut panel, "p");
    press(
        &mut panel,
        &[KeyCode::Tab, KeyCode::Tab, KeyCode::Tab, KeyCode::Tab],
    );
    typed(&mut panel, "12");
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(
        panel.profile_form.as_ref().unwrap().form.focus_row(),
        PIN,
        "a short PIN"
    );
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_apn_and_the_number_take_only_the_characters_they_can_have() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n'), KeyCode::Tab]);
    typed(&mut panel, "a b/c.d-e_f:g\u{e9}");
    assert_eq!(
        panel.profile_form.as_ref().unwrap().form.typed(APN),
        "abc.d-e_f:g"
    );
    press(&mut panel, &[KeyCode::BackTab, KeyCode::BackTab]);
    typed(&mut panel, "*99#x+1 ");
    assert_eq!(
        panel.profile_form.as_ref().unwrap().form.typed(NUMBER),
        "*99#+1"
    );
}

#[test]
fn e_asks_for_the_profile_and_the_form_opens_with_it_when_it_arrives() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('e')]);
    assert!(sent(&mut panel).is_empty(), "not on a profile");
    press(&mut panel, &[KeyCode::Char('j'), KeyCode::Char('e')]);
    assert!(panel.profile_form.is_none(), "not before it arrives");
    assert_eq!(
        sent(&mut panel),
        [Command::Load {
            path: "/p/alpha".into()
        }]
    );
    loaded(&mut panel, "internet");
    let form = &panel.profile_form.as_ref().unwrap().form;
    assert_eq!(
        (form.typed(NAME), form.typed(APN), form.typed(USERNAME)),
        ("alpha", "internet", "u")
    );
    assert!(form.toggled(HOME_ONLY));
    assert_eq!(panel.pending, 0);
}

#[test]
fn a_confirmed_edit_saves_the_profile_and_keeps_the_secrets_when_none_is_typed() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('j'), KeyCode::Char('e')]);
    loaded(&mut panel, "internet");
    press(
        &mut panel,
        &[
            KeyCode::Tab,
            KeyCode::Char('x'),
            KeyCode::Enter,
            KeyCode::Char('y'),
        ],
    );
    let commands = sent(&mut panel);
    let Some(Command::Save { path, profile }) = commands.last() else {
        panic!("expected a save: {commands:?}");
    };
    assert_eq!(
        (path.as_str(), profile.apn.as_str()),
        ("/p/alpha", "internetx")
    );
    assert_eq!(
        (profile.password.as_deref(), profile.pin.as_deref()),
        (None, None)
    );
}

#[test]
fn a_profile_that_cannot_be_read_leaves_a_notice_and_no_form_and_one_nobody_asked_for_opens_nothing()
 {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('j'), KeyCode::Char('e')]);
    panel.apply(Box::new(Message::Loaded(Err("denied".into()))));
    assert!(panel.profile_form.is_none());
    assert_eq!(panel.notice.as_deref(), Some("denied"));
    let mut other = self::panel();
    loaded(&mut other, "x");
    assert!(other.profile_form.is_none());
}

#[test]
fn a_second_e_while_the_profile_is_on_its_way_asks_nothing_more() {
    let mut panel = panel();
    press(
        &mut panel,
        &[KeyCode::Char('j'), KeyCode::Char('e'), KeyCode::Char('e')],
    );
    assert_eq!(sent(&mut panel).len(), 1);
}
