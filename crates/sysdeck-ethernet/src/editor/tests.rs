use std::net::Ipv4Addr;

use sysdeck_core::netconf::{Cidr, Route};

use super::*;

fn target() -> Target {
    Target {
        interface: "/nm/eth0".into(),
        name: "eth0".into(),
        profile: "/p/1".into(),
    }
}

fn editor() -> Editor {
    Editor::new(target(), &Ipv4Settings::default())
}

fn key(editor: &mut Editor, code: KeyCode) -> Outcome {
    editor.handle_key(code)
}

fn go_to(editor: &mut Editor, field: Field) {
    let place = |field| FIELDS.iter().position(|f| *f == field).unwrap();
    while editor.focus != field {
        let way = if place(field) > place(editor.focus) {
            KeyCode::Tab
        } else {
            KeyCode::BackTab
        };
        key(editor, way);
    }
}

fn type_in(editor: &mut Editor, field: Field, text: &str) {
    go_to(editor, field);
    for c in text.chars() {
        key(editor, KeyCode::Char(c));
    }
}

fn manual(editor: &mut Editor) {
    go_to(editor, Field::Method);
    key(editor, KeyCode::Right);
    type_in(editor, Field::Addresses, "192.168.1.5/24");
    type_in(editor, Field::Gateway, "192.168.1.1");
    type_in(editor, Field::Dns, "1.1.1.1, 9.9.9.9");
}

#[test]
fn the_form_starts_with_what_the_profile_has() {
    let settings = Ipv4Settings {
        method: Method::Manual,
        addresses: vec![Cidr {
            address: Ipv4Addr::new(10, 0, 0, 2),
            prefix: 8,
        }],
        gateway: Some(Ipv4Addr::new(10, 0, 0, 1)),
        dns: vec![Ipv4Addr::new(1, 1, 1, 1)],
        ignore_auto_dns: true,
        routes: vec![Route {
            destination: Cidr {
                address: Ipv4Addr::new(10, 9, 0, 0),
                prefix: 16,
            },
            next_hop: Ipv4Addr::new(10, 0, 0, 1),
            metric: Some(5),
        }],
        never_default: true,
    };
    let editor = Editor::new(target(), &settings);
    assert_eq!(editor.method, Method::Manual);
    assert_eq!(editor.text(Field::Addresses), Some("10.0.0.2/8"));
    assert_eq!(editor.text(Field::Gateway), Some("10.0.0.1"));
    assert_eq!(editor.text(Field::Dns), Some("1.1.1.1"));
    assert_eq!(
        editor.text(Field::Routes),
        Some("10.9.0.0/16 via 10.0.0.1 metric 5")
    );
    assert!(editor.ignore_auto_dns && editor.never_default);
    assert_eq!(editor.build(), Ok(settings));
    assert_eq!(editor.text(Field::Method), None);
}

#[test]
fn tab_and_the_arrows_move_the_focus_and_stop_at_the_ends() {
    let mut editor = editor();
    key(&mut editor, KeyCode::Up);
    assert_eq!(editor.focus, Field::Method);
    key(&mut editor, KeyCode::Tab);
    assert_eq!(editor.focus, Field::Addresses);
    key(&mut editor, KeyCode::Down);
    key(&mut editor, KeyCode::BackTab);
    assert_eq!(editor.focus, Field::Addresses);
    for _ in 0..20 {
        key(&mut editor, KeyCode::Tab);
    }
    assert_eq!(editor.focus, Field::NeverDefault);
}

#[test]
fn the_method_cycles_both_ways_around() {
    let mut editor = editor();
    for expected in [
        Method::Manual,
        Method::LinkLocal,
        Method::Disabled,
        Method::Auto,
    ] {
        key(&mut editor, KeyCode::Right);
        assert_eq!(editor.method, expected);
    }
    key(&mut editor, KeyCode::Left);
    assert_eq!(editor.method, Method::Disabled);
    key(&mut editor, KeyCode::Char(' '));
    assert_eq!(editor.method, Method::Auto);
}

#[test]
fn space_flips_the_switches_and_is_text_in_the_others() {
    let mut editor = editor();
    go_to(&mut editor, Field::IgnoreAutoDns);
    key(&mut editor, KeyCode::Char(' '));
    assert!(editor.ignore_auto_dns);
    key(&mut editor, KeyCode::Char(' '));
    assert!(!editor.ignore_auto_dns);
    go_to(&mut editor, Field::NeverDefault);
    key(&mut editor, KeyCode::Char(' '));
    assert!(editor.never_default);
    type_in(&mut editor, Field::Dns, "1 2");
    assert_eq!(editor.dns, "1 2");
}

#[test]
fn typing_goes_to_the_field_with_the_focus_and_backspace_takes_it_back() {
    let mut editor = editor();
    type_in(&mut editor, Field::Gateway, "10.0.0.1");
    assert_eq!(editor.gateway, "10.0.0.1");
    key(&mut editor, KeyCode::Backspace);
    assert_eq!(editor.gateway, "10.0.0.");
    assert_eq!(editor.addresses, "");
    go_to(&mut editor, Field::Method);
    key(&mut editor, KeyCode::Char('x'));
    key(&mut editor, KeyCode::Backspace);
    assert_eq!(
        editor.method,
        Method::Auto,
        "typing does nothing on a switch"
    );
}

#[test]
fn only_printable_ascii_is_taken_and_only_up_to_the_limit() {
    let mut editor = editor();
    go_to(&mut editor, Field::Dns);
    for code in [KeyCode::Char('\u{f1}'), KeyCode::Char('\n'), KeyCode::F(1)] {
        key(&mut editor, code);
    }
    assert_eq!(editor.dns, "");
    for _ in 0..MAX_TEXT + 10 {
        key(&mut editor, KeyCode::Char('1'));
    }
    assert_eq!(editor.dns.len(), MAX_TEXT);
}

#[test]
fn enter_with_good_settings_asks_for_a_yes_and_y_applies_them() {
    let mut editor = editor();
    manual(&mut editor);
    assert_eq!(key(&mut editor, KeyCode::Enter), Outcome::Open);
    let asked = editor.confirming.clone().expect("it asks");
    assert_eq!(asked.method, Method::Manual);
    let outcome = key(&mut editor, KeyCode::Char('y'));
    assert_eq!(
        outcome,
        Outcome::Apply(Command::Save {
            interface: "/nm/eth0".into(),
            profile: "/p/1".into(),
            ipv4: asked,
        })
    );
    assert!(editor.confirming.is_none());
}

#[test]
fn any_other_key_than_y_goes_back_to_the_form_without_applying() {
    let mut editor = editor();
    manual(&mut editor);
    key(&mut editor, KeyCode::Enter);
    assert_eq!(key(&mut editor, KeyCode::Char('n')), Outcome::Open);
    assert!(editor.confirming.is_none());
    assert_eq!(
        editor.addresses, "192.168.1.5/24",
        "what was typed is still there"
    );
}

#[test]
fn a_mistake_is_told_and_nothing_is_asked() {
    let mut editor = editor();
    manual(&mut editor);
    type_in(&mut editor, Field::Gateway, "x");
    key(&mut editor, KeyCode::Enter);
    assert_eq!(
        editor.issue,
        Some(Issue::Parse(Field::Gateway, ParseError::Address))
    );
    assert!(editor.confirming.is_none());
}

#[test]
fn each_field_names_itself_in_its_mistake() {
    for (field, text, error) in [
        (Field::Addresses, "10.0.0.1", ParseError::Prefix),
        (Field::Dns, "x", ParseError::Address),
        (Field::Routes, "10.1.0.0/16", ParseError::Route),
    ] {
        let mut editor = editor();
        type_in(&mut editor, field, text);
        key(&mut editor, KeyCode::Enter);
        assert_eq!(editor.issue, Some(Issue::Parse(field, error)), "{field:?}");
    }
}

#[test]
fn settings_that_do_not_pass_the_checks_are_told_and_not_applied() {
    let mut editor = editor();
    type_in(&mut editor, Field::Addresses, "10.0.0.2/24");
    key(&mut editor, KeyCode::Enter);
    assert_eq!(editor.issue, Some(Issue::Config(ConfigError::NotManual)));
    go_to(&mut editor, Field::Method);
    key(&mut editor, KeyCode::Right);
    type_in(&mut editor, Field::Gateway, "10.9.9.9");
    key(&mut editor, KeyCode::Enter);
    assert!(matches!(
        editor.issue,
        Some(Issue::Config(ConfigError::GatewayOffLink(_)))
    ));
}

#[test]
fn the_next_edit_clears_the_mistake() {
    let mut editor = editor();
    type_in(&mut editor, Field::Dns, "x");
    key(&mut editor, KeyCode::Enter);
    assert!(editor.issue.is_some());
    key(&mut editor, KeyCode::Backspace);
    assert!(editor.issue.is_none());
}

#[test]
fn escape_closes_the_form_and_an_empty_gateway_means_none() {
    let mut editor = editor();
    assert_eq!(key(&mut editor, KeyCode::Esc), Outcome::Cancelled);
    assert_eq!(editor.build().unwrap().gateway, None);
}
