//! What the form says when what was typed cannot be applied.

use super::{
    tests::{form, go_to, key, manual, switch, type_in},
    *,
};

#[test]
fn a_mistake_is_told_with_its_field_and_nothing_is_asked() {
    let mut form = form();
    manual(&mut form);
    type_in(&mut form, Field::Gateway, "x");
    key(&mut form, KeyCode::Enter);
    let expected = Issue::Parse(Proto::V4, Field::Gateway, ParseError::Address);
    assert_eq!(form.issue, Some(expected));
    assert!(form.confirming.is_none());
}

#[test]
fn each_field_names_itself_in_its_mistake() {
    for (field, text, error) in [
        (Field::Addresses, "10.0.0.1", ParseError::Prefix),
        (Field::Dns, "x", ParseError::Address),
        (Field::Routes, "10.1.0.0/16", ParseError::Route),
    ] {
        let mut form = form();
        type_in(&mut form, field, text);
        key(&mut form, KeyCode::Enter);
        assert_eq!(
            form.issue,
            Some(Issue::Parse(Proto::V4, field, error)),
            "{field:?}"
        );
    }
}

#[test]
fn settings_that_do_not_pass_the_checks_are_told_and_not_applied() {
    let mut form = form();
    type_in(&mut form, Field::Addresses, "10.0.0.2/24");
    key(&mut form, KeyCode::Enter);
    assert_eq!(
        form.issue,
        Some(Issue::Config(Proto::V4, ConfigError::NotManual))
    );
    go_to(&mut form, Field::Method);
    key(&mut form, KeyCode::Right);
    type_in(&mut form, Field::Gateway, "10.9.9.9");
    key(&mut form, KeyCode::Enter);
    assert!(matches!(
        form.issue,
        Some(Issue::Config(Proto::V4, ConfigError::GatewayOffLink(_)))
    ));
}

#[test]
fn a_mistake_on_the_page_that_is_not_shown_brings_that_page_up() {
    let mut form = form();
    switch(&mut form);
    type_in(&mut form, Field::Addresses, "fd00::5/64");
    key(&mut form, KeyCode::BackTab);
    key(&mut form, KeyCode::BackTab);
    key(&mut form, KeyCode::BackTab);
    key(&mut form, KeyCode::Left);
    assert_eq!(form.proto, Proto::V4);
    key(&mut form, KeyCode::Enter);
    assert_eq!(form.proto, Proto::V6, "the page with the mistake is shown");
    assert_eq!(
        form.issue,
        Some(Issue::Config(Proto::V6, ConfigError::NotManual))
    );
}

#[test]
fn an_address_of_the_other_family_is_refused_in_a_page() {
    let mut form = form();
    go_to(&mut form, Field::Method);
    key(&mut form, KeyCode::Right);
    type_in(&mut form, Field::Addresses, "fd00::5/64");
    key(&mut form, KeyCode::Enter);
    let expected = Issue::Parse(Proto::V4, Field::Addresses, ParseError::Address);
    assert_eq!(form.issue, Some(expected));
}

#[test]
fn the_next_edit_clears_the_mistake() {
    let mut form = form();
    type_in(&mut form, Field::Dns, "x");
    key(&mut form, KeyCode::Enter);
    assert!(form.issue.is_some());
    key(&mut form, KeyCode::Backspace);
    assert!(form.issue.is_none());
}

#[test]
fn escape_closes_the_form_and_an_empty_gateway_means_none() {
    let mut form = form();
    assert_eq!(key(&mut form, KeyCode::Esc), Outcome::Cancelled);
    assert_eq!(form.build().unwrap().v4.gateway, None);
}
