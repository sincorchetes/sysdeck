use super::*;

fn titles(groups: &[ShortcutGroup]) -> Vec<&str> {
    groups.iter().map(|g| g.title.as_str()).collect()
}

#[test]
fn it_starts_closed() {
    assert!(!HelpModal::default().is_open());
}

#[test]
fn opening_it_starts_at_the_top() {
    let mut modal = HelpModal::default();
    modal.open();
    modal.handle_key(KeyCode::PageDown);
    assert_eq!(modal.scroll_mut().offset(), 10);
    modal.handle_key(KeyCode::Esc);

    modal.open();

    assert!(modal.is_open());
    assert_eq!(modal.scroll_mut().offset(), 0);
}

#[test]
fn the_keys_that_go_back_close_it() {
    for code in [
        KeyCode::Esc,
        KeyCode::Left,
        KeyCode::Char('?'),
        KeyCode::Char('q'),
        KeyCode::Char('h'),
    ] {
        let mut modal = HelpModal::default();
        modal.open();

        modal.handle_key(code);

        assert!(!modal.is_open(), "{code:?}");
    }
}

#[test]
fn the_scrolling_keys_scroll_and_leave_it_open() {
    let mut modal = HelpModal::default();
    modal.open();

    for code in [KeyCode::Down, KeyCode::Char('j'), KeyCode::PageDown] {
        modal.handle_key(code);
    }
    assert_eq!(modal.scroll_mut().offset(), 12);
    modal.handle_key(KeyCode::Up);
    modal.handle_key(KeyCode::Char('k'));
    modal.handle_key(KeyCode::PageUp);

    assert!(modal.is_open());
    assert_eq!(modal.scroll_mut().offset(), 0);
}

#[test]
fn any_other_key_does_nothing() {
    let mut modal = HelpModal::default();
    modal.open();

    for code in [
        KeyCode::Char('x'),
        KeyCode::Enter,
        KeyCode::Tab,
        KeyCode::F(1),
    ] {
        modal.handle_key(code);
    }

    assert!(modal.is_open());
    assert_eq!(modal.scroll_mut().offset(), 0);
}

#[test]
fn the_shell_lists_its_own_keys() {
    let group = shell_group();

    let keys: Vec<&str> = group.shortcuts.iter().map(|s| s.keys.as_str()).collect();
    let expected = [
        "?",
        "↑/k ↓/j",
        "b",
        "c",
        "Ctrl+B m",
        "#",
        "Enter/l",
        "Esc/h/←",
        "q",
    ];
    assert_eq!(keys, expected);
    assert!(
        group
            .shortcuts
            .iter()
            .all(|s| !s.what.is_empty() && !s.what.contains("help_modal"))
    );
}

#[test]
fn the_panels_groups_come_first_and_the_shells_last() {
    let own = vec![
        ShortcutGroup::new("Views", vec![Shortcut::new("Tab", "switch")]),
        ShortcutGroup::new("Tree", vec![Shortcut::new("p", "processes")]),
    ];

    let all = groups("Tasks", own);

    assert_eq!(titles(&all), ["Views", "Tree", "Everywhere"]);
}

#[test]
fn a_panel_that_says_nothing_gets_a_line_that_says_so() {
    let all = groups("Wifi", vec![]);

    assert_eq!(titles(&all), ["Wifi", "Everywhere"]);
    let line = &all[0].shortcuts[0];
    assert_eq!(line.keys, "");
    assert_eq!(line.what, "This module has no shortcuts yet.");
}

#[test]
fn the_words_come_in_spanish_too() {
    assert_eq!(
        t!("help_modal.shell.quit", locale = "es-ES"),
        "Salir de sysdeck"
    );
}
