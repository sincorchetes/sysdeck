use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use sysdeck_core::netconf::Ipv4Settings;

use super::*;
use crate::editor::Target;

fn editor() -> Editor {
    let target = Target {
        interface: "/nm/eth0".into(),
        name: "eth0".into(),
        profile: "/p/1".into(),
    };
    Editor::new(target, &Ipv4Settings::default())
}

fn render(editor: &Editor, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(editor, f, f.area())).unwrap();
    terminal.backend().buffer().clone()
}

fn screen(editor: &Editor, width: u16, height: u16) -> String {
    let buffer = render(editor, width, height);
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn press(editor: &mut Editor, keys: &[KeyCode]) {
    for key in keys {
        editor.handle_key(*key);
    }
}

#[test]
fn the_box_is_titled_with_the_interface_and_lists_every_field() {
    let text = screen(&editor(), 100, 16);
    assert!(text.contains("IPv4 of eth0"));
    for label in [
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
fn the_method_and_the_switches_show_their_state() {
    let mut editor = editor();
    assert!(screen(&editor, 100, 16).contains("\u{2039} Automatic (DHCP) \u{203a}"));
    press(&mut editor, &[KeyCode::Right]);
    assert!(screen(&editor, 100, 16).contains("Manual"));
    editor.ignore_auto_dns = true;
    let text = screen(&editor, 100, 16);
    assert!(text.contains("[x]") && text.contains("[ ]"));
}

#[test]
fn the_field_with_the_focus_is_marked_and_shows_the_place_of_the_typing() {
    let mut editor = editor();
    press(
        &mut editor,
        &[KeyCode::Tab, KeyCode::Char('1'), KeyCode::Char('0')],
    );
    let buffer = render(&editor, 100, 16);
    let text = screen(&editor, 100, 16);
    let row = text.lines().find(|l| l.contains("Addresses")).unwrap();
    assert!(row.contains("\u{25b8}") && row.contains("10_"));
    let other = text.lines().find(|l| l.contains("Gateway")).unwrap();
    assert!(!other.contains('_') && !other.contains("\u{25b8}"));
    let y = text.lines().position(|l| l.contains("10_")).unwrap();
    let x = text.lines().nth(y).unwrap().find("10_").unwrap();
    let column = u16::try_from(text.lines().nth(y).unwrap()[..x].chars().count()).unwrap();
    assert_eq!(
        buffer[(column, u16::try_from(y).unwrap())].fg,
        palette::ACCENT
    );
}

#[test]
fn a_long_text_shows_its_end() {
    let mut editor = editor();
    press(&mut editor, &[KeyCode::Tab]);
    for _ in 0..80 {
        press(&mut editor, &[KeyCode::Char('9')]);
    }
    press(&mut editor, &[KeyCode::Char('1')]);
    assert!(screen(&editor, 100, 16).contains("91_"));
}

#[test]
fn a_mistake_is_told_in_red_and_the_question_in_yellow() {
    let mut editor = editor();
    press(
        &mut editor,
        &[KeyCode::Tab, KeyCode::Char('x'), KeyCode::Enter],
    );
    let buffer = render(&editor, 100, 16);
    let text = screen(&editor, 100, 16);
    assert!(text.contains("Addresses: write the prefix too"));
    let y = text
        .lines()
        .position(|l| l.contains("write the prefix"))
        .unwrap();
    let x = text.lines().nth(y).unwrap().find("Addresses:").unwrap();
    let column = u16::try_from(text.lines().nth(y).unwrap()[..x].chars().count()).unwrap();
    assert_eq!(buffer[(column, u16::try_from(y).unwrap())].fg, palette::BAD);

    let mut fine = self::editor();
    press(&mut fine, &[KeyCode::Enter]);
    assert!(screen(&fine, 100, 16).contains("connect eth0 again? y: yes"));
}

#[test]
fn every_mistake_has_its_own_sentence_with_what_is_wrong() {
    use sysdeck_core::netconf::ParseError;
    let address: std::net::Ipv4Addr = "10.1.1.1".parse().unwrap();
    for (issue, part) in [
        (Issue::Parse(Field::Dns, ParseError::TooLong), "too long"),
        (
            Issue::Parse(Field::Dns, ParseError::Address),
            "not a valid IPv4",
        ),
        (Issue::Parse(Field::Addresses, ParseError::Prefix), "prefix"),
        (Issue::Parse(Field::Routes, ParseError::Route), "via"),
        (
            Issue::Config(ConfigError::NoAddress),
            "at least one address",
        ),
        (Issue::Config(ConfigError::NotManual), "Manual method"),
        (
            Issue::Config(ConfigError::TooMany(Kind::Addresses)),
            "Too many addresses",
        ),
        (
            Issue::Config(ConfigError::TooMany(Kind::Dns)),
            "Too many DNS",
        ),
        (
            Issue::Config(ConfigError::TooMany(Kind::Routes)),
            "Too many routes",
        ),
        (Issue::Config(ConfigError::BadPrefix(40)), "prefix 40"),
        (
            Issue::Config(ConfigError::Unusable(address)),
            "10.1.1.1 cannot",
        ),
        (
            Issue::Config(ConfigError::GatewayIsOwn(address)),
            "own addresses",
        ),
        (
            Issue::Config(ConfigError::GatewayOffLink(address)),
            "not on the network",
        ),
        (Issue::Config(ConfigError::BadDestination), "default route"),
    ] {
        assert!(issue_text(&issue).contains(part), "{issue:?}");
    }
}

#[test]
fn the_box_fits_a_small_area() {
    assert!(screen(&editor(), 40, 8).contains("IPv4 of eth0"));
}
