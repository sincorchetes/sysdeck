use std::net::Ipv6Addr;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use sysdeck_core::netconf::IpConfig;

use super::*;

fn form() -> IpForm {
    IpForm::new("eth0", &IpConfig::default())
}

fn render(form: &IpForm, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(form, f, f.area())).unwrap();
    terminal.backend().buffer().clone()
}

fn screen(form: &IpForm, width: u16, height: u16) -> String {
    let buffer = render(form, width, height);
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn press(form: &mut IpForm, keys: &[KeyCode]) {
    for key in keys {
        form.handle_key(*key);
    }
}

/// Where `needle` starts on the screen, as column and row.
fn find(text: &str, needle: &str) -> (u16, u16) {
    for (y, row) in text.lines().enumerate() {
        if let Some(byte) = row.find(needle) {
            let x = row[..byte].chars().count();
            return (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
        }
    }
    panic!("{needle:?} is not on the screen");
}

#[test]
fn the_box_is_titled_with_the_interface_and_lists_every_field() {
    let text = screen(&form(), 100, 18);
    assert!(text.contains("IP of eth0"));
    for label in [
        "Protocol",
        "Method",
        "Addresses",
        "Gateway",
        "DNS servers",
        "Ignore DNS from DHCP",
        "Routes",
        "Not the default route",
    ] {
        assert!(text.contains(label), "{label}");
    }
    assert!(text.contains("Tab: next field"));
}

#[test]
fn the_page_on_screen_is_named_and_the_protocol_switches_it() {
    let mut form = form();
    assert!(screen(&form, 100, 18).contains("\u{2039} IPv4 \u{203a}"));
    press(&mut form, &[KeyCode::Right]);
    assert!(screen(&form, 100, 18).contains("\u{2039} IPv6 \u{203a}"));
}

#[test]
fn the_method_and_the_switches_show_their_state() {
    let mut form = form();
    press(&mut form, &[KeyCode::Tab]);
    assert!(screen(&form, 100, 18).contains("\u{2039} Automatic (DHCP) \u{203a}"));
    press(&mut form, &[KeyCode::Right]);
    assert!(screen(&form, 100, 18).contains("Manual"));
    press(
        &mut form,
        &[
            KeyCode::BackTab,
            KeyCode::Right,
            KeyCode::Tab,
            KeyCode::Right,
        ],
    );
    let text = screen(&form, 100, 18);
    assert!(
        text.contains("DHCPv6 only"),
        "the IPv6 page has its own methods"
    );
}

#[test]
fn the_field_with_the_focus_is_marked_and_shows_the_place_of_the_typing() {
    let mut form = form();
    press(
        &mut form,
        &[
            KeyCode::Tab,
            KeyCode::Tab,
            KeyCode::Char('1'),
            KeyCode::Char('0'),
        ],
    );
    let buffer = render(&form, 100, 18);
    let text = screen(&form, 100, 18);
    let row = text.lines().find(|l| l.contains("Addresses")).unwrap();
    assert!(row.contains("\u{25b8}") && row.contains("10_"));
    let other = text.lines().find(|l| l.contains("Gateway")).unwrap();
    assert!(!other.contains('_') && !other.contains("\u{25b8}"));
    let (x, y) = find(&text, "10_");
    assert_eq!(buffer[(x, y)].fg, palette::accent());
}

#[test]
fn a_long_text_shows_its_end() {
    let mut form = form();
    press(&mut form, &[KeyCode::Tab, KeyCode::Tab]);
    for _ in 0..80 {
        press(&mut form, &[KeyCode::Char('9')]);
    }
    press(&mut form, &[KeyCode::Char('1')]);
    assert!(screen(&form, 100, 18).contains("91_"));
}

#[test]
fn a_mistake_is_told_in_red_with_the_family_and_the_question_in_yellow() {
    let mut form = form();
    press(
        &mut form,
        &[
            KeyCode::Tab,
            KeyCode::Tab,
            KeyCode::Char('x'),
            KeyCode::Enter,
        ],
    );
    let buffer = render(&form, 100, 18);
    let text = screen(&form, 100, 18);
    assert!(text.contains("IPv4: Addresses: write the prefix too"));
    let (x, y) = find(&text, "IPv4: Addresses");
    assert_eq!(buffer[(x, y)].fg, palette::bad());

    let mut fine = self::form();
    press(&mut fine, &[KeyCode::Enter]);
    let text = screen(&fine, 100, 18);
    assert!(text.contains("profile of eth0"));
    let (x, y) = find(&text, "Save in the profile");
    assert_eq!(render(&fine, 100, 18)[(x, y)].fg, palette::warn());
}

#[test]
fn every_mistake_has_its_own_sentence_with_what_is_wrong() {
    let address: std::net::IpAddr = "10.1.1.1".parse().unwrap();
    for (issue, part) in [
        (
            Issue::Parse(Proto::V4, Field::Dns, ParseError::TooLong),
            "too long",
        ),
        (
            Issue::Parse(Proto::V4, Field::Dns, ParseError::Address),
            "not a valid address",
        ),
        (
            Issue::Parse(Proto::V4, Field::Addresses, ParseError::Prefix),
            "prefix",
        ),
        (
            Issue::Parse(Proto::V4, Field::Routes, ParseError::Route),
            "via",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::NoAddress),
            "at least one address",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::NotManual),
            "Manual method",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::BadMethod),
            "does not exist",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::TooMany(Kind::Addresses)),
            "Too many addresses",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::TooMany(Kind::Dns)),
            "Too many DNS",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::TooMany(Kind::Routes)),
            "Too many routes",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::BadPrefix(40)),
            "prefix 40",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::Unusable(address)),
            "10.1.1.1 cannot",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::GatewayIsOwn(address)),
            "own addresses",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::GatewayOffLink(address)),
            "not on the network",
        ),
        (
            Issue::Config(Proto::V4, ConfigError::BadDestination),
            "default route",
        ),
    ] {
        assert!(issue_text(&issue).contains(part), "{issue:?}");
    }
}

#[test]
fn a_mistake_in_ipv6_says_so() {
    let issue = Issue::Config(Proto::V6, ConfigError::Unusable(Ipv6Addr::LOCALHOST.into()));
    let text = issue_text(&issue);
    assert!(text.starts_with("IPv6: ") && text.contains("::1"), "{text}");
}

#[test]
fn the_box_fits_a_small_area() {
    assert!(screen(&form(), 40, 8).contains("IP of eth0"));
}
