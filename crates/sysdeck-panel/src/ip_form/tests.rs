use std::net::Ipv4Addr;

use sysdeck_core::netconf::{Cidr, Ipv4Settings, Ipv6Settings, Method, Route};

use super::*;

pub(super) fn form() -> IpForm {
    IpForm::new("eth0", &IpConfig::default())
}

pub(super) fn key(form: &mut IpForm, code: KeyCode) -> Outcome {
    form.handle_key(code)
}

pub(super) fn go_to(form: &mut IpForm, field: Field) {
    let place = |field| FIELDS.iter().position(|f| *f == field).unwrap();
    while form.focus != field {
        let way = if place(field) > place(form.focus) {
            KeyCode::Tab
        } else {
            KeyCode::BackTab
        };
        key(form, way);
    }
}

pub(super) fn type_in(form: &mut IpForm, field: Field, text: &str) {
    go_to(form, field);
    for c in text.chars() {
        key(form, KeyCode::Char(c));
    }
}

/// Shows the page of the other family.
pub(super) fn switch(form: &mut IpForm) {
    go_to(form, Field::Protocol);
    key(form, KeyCode::Right);
}

pub(super) fn manual(form: &mut IpForm) {
    go_to(form, Field::Method);
    key(form, KeyCode::Right);
    type_in(form, Field::Addresses, "192.168.1.5/24");
    type_in(form, Field::Gateway, "192.168.1.1");
    type_in(form, Field::Dns, "1.1.1.1, 9.9.9.9");
}

fn config() -> IpConfig {
    IpConfig {
        v4: Ipv4Settings {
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
        },
        v6: Ipv6Settings {
            method: Method::Manual,
            addresses: vec![Cidr {
                address: "fd00:1::5".parse().unwrap(),
                prefix: 64,
            }],
            dns: vec!["fd00::53".parse().unwrap()],
            ..Ipv6Settings::default()
        },
    }
}

#[test]
fn the_form_starts_with_what_the_profile_has_in_both_families() {
    let mut form = IpForm::new("eth0", &config());
    assert_eq!(form.proto, Proto::V4);
    assert_eq!(form.page().text(Field::Addresses), Some("10.0.0.2/8"));
    assert_eq!(form.page().text(Field::Gateway), Some("10.0.0.1"));
    assert_eq!(
        form.page().text(Field::Routes),
        Some("10.9.0.0/16 via 10.0.0.1 metric 5")
    );
    assert!(form.page().ignore_auto_dns && form.page().never_default);
    assert_eq!(form.page().text(Field::Method), None);
    switch(&mut form);
    assert_eq!(form.page().text(Field::Addresses), Some("fd00:1::5/64"));
    assert_eq!(form.page().text(Field::Dns), Some("fd00::53"));
    assert_eq!(form.build(), Ok(config()));
}

#[test]
fn the_protocol_switches_between_two_pages_that_keep_their_own_text() {
    let mut form = form();
    type_in(&mut form, Field::Dns, "1.1.1.1");
    switch(&mut form);
    assert_eq!(form.proto, Proto::V6);
    assert_eq!(form.page().text(Field::Dns), Some(""));
    type_in(&mut form, Field::Dns, "fd00::53");
    key(&mut form, KeyCode::BackTab);
    key(&mut form, KeyCode::BackTab);
    key(&mut form, KeyCode::BackTab);
    key(&mut form, KeyCode::BackTab);
    assert_eq!(form.focus, Field::Protocol);
    key(&mut form, KeyCode::Left);
    assert_eq!(form.proto, Proto::V4);
    assert_eq!(form.page().text(Field::Dns), Some("1.1.1.1"));
}

#[test]
fn tab_and_the_arrows_move_the_focus_and_stop_at_the_ends() {
    let mut form = form();
    key(&mut form, KeyCode::Up);
    assert_eq!(form.focus, Field::Protocol);
    key(&mut form, KeyCode::Tab);
    assert_eq!(form.focus, Field::Method);
    key(&mut form, KeyCode::Down);
    key(&mut form, KeyCode::BackTab);
    assert_eq!(form.focus, Field::Method);
    for _ in 0..20 {
        key(&mut form, KeyCode::Tab);
    }
    assert_eq!(form.focus, Field::NeverDefault);
}

#[test]
fn the_ipv4_methods_cycle_both_ways_around() {
    let mut form = form();
    go_to(&mut form, Field::Method);
    for expected in [
        Method::Manual,
        Method::LinkLocal,
        Method::Disabled,
        Method::Auto,
    ] {
        key(&mut form, KeyCode::Right);
        assert_eq!(form.page().method, expected);
    }
    key(&mut form, KeyCode::Left);
    assert_eq!(form.page().method, Method::Disabled);
    key(&mut form, KeyCode::Char(' '));
    assert_eq!(form.page().method, Method::Auto);
}

#[test]
fn ipv6_has_two_more_methods_in_its_cycle() {
    let mut form = form();
    switch(&mut form);
    go_to(&mut form, Field::Method);
    let mut seen = vec![form.page().method];
    for _ in 0..5 {
        key(&mut form, KeyCode::Right);
        seen.push(form.page().method);
    }
    assert_eq!(
        seen,
        [
            Method::Auto,
            Method::Dhcp,
            Method::Manual,
            Method::LinkLocal,
            Method::Ignore,
            Method::Disabled
        ]
    );
}

#[test]
fn space_flips_the_switches_and_is_text_in_the_others() {
    let mut form = form();
    go_to(&mut form, Field::IgnoreAutoDns);
    key(&mut form, KeyCode::Char(' '));
    assert!(form.page().ignore_auto_dns);
    key(&mut form, KeyCode::Char(' '));
    assert!(!form.page().ignore_auto_dns);
    go_to(&mut form, Field::NeverDefault);
    key(&mut form, KeyCode::Char(' '));
    assert!(form.page().never_default);
    type_in(&mut form, Field::Dns, "1 2");
    assert_eq!(form.page().text(Field::Dns), Some("1 2"));
}

#[test]
fn typing_goes_to_the_field_with_the_focus_and_backspace_takes_it_back() {
    let mut form = form();
    type_in(&mut form, Field::Gateway, "10.0.0.1");
    key(&mut form, KeyCode::Backspace);
    assert_eq!(form.page().text(Field::Gateway), Some("10.0.0."));
    assert_eq!(form.page().text(Field::Addresses), Some(""));
    go_to(&mut form, Field::Method);
    key(&mut form, KeyCode::Char('x'));
    key(&mut form, KeyCode::Backspace);
    assert_eq!(
        form.page().method,
        Method::Auto,
        "typing does nothing on a switch"
    );
}

#[test]
fn only_printable_ascii_is_taken_and_only_up_to_the_limit() {
    let mut form = form();
    go_to(&mut form, Field::Dns);
    for code in [KeyCode::Char('\u{f1}'), KeyCode::Char('\n'), KeyCode::F(1)] {
        key(&mut form, code);
    }
    assert_eq!(form.page().text(Field::Dns), Some(""));
    for _ in 0..MAX_TEXT + 10 {
        key(&mut form, KeyCode::Char('1'));
    }
    assert_eq!(form.page().text(Field::Dns).map(str::len), Some(MAX_TEXT));
}

#[test]
fn enter_with_good_settings_asks_for_a_yes_and_y_applies_them() {
    let mut form = form();
    manual(&mut form);
    assert_eq!(key(&mut form, KeyCode::Enter), Outcome::Open);
    let asked = form.confirming.clone().expect("it asks");
    assert_eq!(asked.v4.method, Method::Manual);
    assert_eq!(asked.v6, Ipv6Settings::default());
    assert_eq!(key(&mut form, KeyCode::Char('y')), Outcome::Apply(asked));
    assert!(form.confirming.is_none());
}

#[test]
fn any_other_key_than_y_goes_back_to_the_form_without_applying() {
    let mut form = form();
    manual(&mut form);
    key(&mut form, KeyCode::Enter);
    assert_eq!(key(&mut form, KeyCode::Char('n')), Outcome::Open);
    assert!(form.confirming.is_none());
    assert_eq!(form.page().text(Field::Addresses), Some("192.168.1.5/24"));
}

#[test]
fn going_back_from_the_first_method_wraps_to_the_last_in_both_families() {
    let mut form = form();
    go_to(&mut form, Field::Method);
    key(&mut form, KeyCode::Left);
    assert_eq!(form.page().method, Method::Disabled);
    switch(&mut form);
    go_to(&mut form, Field::Method);
    key(&mut form, KeyCode::Left);
    assert_eq!(
        form.page().method,
        Method::Disabled,
        "IPv6 has six methods, not four"
    );
    key(&mut form, KeyCode::Right);
    assert_eq!(form.page().method, Method::Auto);
}
