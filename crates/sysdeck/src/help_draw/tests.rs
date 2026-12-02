use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::Shortcut;

use super::*;

fn groups() -> Vec<ShortcutGroup> {
    vec![
        ShortcutGroup::new(
            "Views",
            vec![
                Shortcut::new("Tab", "switch the view"),
                Shortcut::new("j/k PgUp/PgDn", "move"),
            ],
        ),
        ShortcutGroup::new("Menus", vec![Shortcut::new("Esc", "cancel")]),
    ]
}

fn open() -> HelpModal {
    let mut modal = HelpModal::default();
    modal.open();
    modal
}

fn render(modal: &mut HelpModal, groups: &[ShortcutGroup], width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(f, "Tasks", groups, modal)).unwrap();
    term.backend().to_string()
}

#[test]
fn a_closed_modal_draws_nothing() {
    let mut modal = HelpModal::default();

    let out = render(&mut modal, &groups(), 80, 20);

    assert!(!out.contains('╭') && !out.contains("Help"), "{out}");
}

#[test]
fn the_box_is_titled_with_the_panel_and_has_a_footer_that_says_how_to_close() {
    let out = render(&mut open(), &groups(), 80, 20);

    assert!(out.contains("Help · Tasks"), "{out}");
    assert!(out.contains("Esc/?: close"), "{out}");
    assert!(out.contains('╭') && out.contains('╯'), "{out}");
}

#[test]
fn each_group_has_its_title_and_each_key_its_words() {
    let out = render(&mut open(), &groups(), 80, 20);

    for text in [
        "Views",
        "Menus",
        "Tab",
        "switch the view",
        "PgUp/PgDn",
        "cancel",
    ] {
        assert!(out.contains(text), "{text} missing in\n{out}");
    }
}

#[test]
fn the_words_line_up_in_one_column() {
    let lines = lines(&groups());

    let at = |needle: &str| {
        let text: String = lines
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.content.as_ref()))
            .collect::<Vec<_>>()
            .join("\n");
        let line = text
            .lines()
            .find(|l| l.contains(needle))
            .unwrap()
            .to_owned();
        line.find(needle).unwrap()
    };
    assert_eq!(at("switch the view"), at("cancel"));
}

#[test]
fn the_groups_are_told_apart_by_a_blank_line() {
    let lines = lines(&groups());

    let blank = lines.iter().filter(|l| l.width() == 0).count();
    assert_eq!(blank, 1, "between the two groups, none before the first");
}

#[test]
fn a_title_is_in_the_accent_color_and_a_key_is_bold() {
    let lines = lines(&groups());

    assert_eq!(lines[0].style.fg, Some(palette::accent()));
    assert!(
        lines[1].spans[0]
            .style
            .add_modifier
            .contains(Modifier::BOLD)
    );
}

#[test]
fn a_list_taller_than_the_screen_scrolls() {
    let long: Vec<ShortcutGroup> = vec![ShortcutGroup::new(
        "Many",
        (0..40)
            .map(|n| Shortcut::new(format!("k{n:02}"), format!("does {n:02}")))
            .collect(),
    )];
    let mut modal = open();

    let top = render(&mut modal, &long, 80, 14);
    assert!(top.contains("k00") && !top.contains("k39"), "{top}");

    for _ in 0..100 {
        modal.handle_key(crossterm::event::KeyCode::Down);
    }
    let bottom = render(&mut modal, &long, 80, 14);
    assert!(
        bottom.contains("k39") && !bottom.contains("k00"),
        "{bottom}"
    );
    assert!(
        bottom.contains("Esc/?: close"),
        "the footer stays: {bottom}"
    );
}

#[test]
fn the_box_is_centered_and_never_wider_than_a_hundred() {
    let out = render(&mut open(), &groups(), 160, 30);
    let rows: Vec<&str> = out.lines().collect();

    let top = rows.iter().position(|l| l.contains('╭')).unwrap();
    let left = rows[top].find('╭').unwrap();
    let right = rows[top].find('╮').unwrap();
    assert!(left >= 20, "{left}");
    assert_eq!(rows[top][left..right + '╮'.len_utf8()].chars().count(), 100);
}

#[test]
fn a_small_screen_does_not_panic() {
    for (width, height) in [(1, 1), (6, 3), (20, 8), (40, 12)] {
        render(&mut open(), &groups(), width, height);
    }
}

#[test]
fn an_empty_list_draws_just_the_box() {
    let out = render(&mut open(), &[], 80, 20);

    assert!(out.contains("Help · Tasks"), "{out}");
}
