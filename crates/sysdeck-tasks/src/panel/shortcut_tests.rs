//! The keys the help modal lists for the Tasks panel.

use sysdeck_panel::ShortcutGroup;

use super::*;

fn titles(groups: &[ShortcutGroup]) -> Vec<&str> {
    groups.iter().map(|g| g.title.as_str()).collect()
}

fn keys(group: &ShortcutGroup) -> Vec<&str> {
    group.shortcuts.iter().map(|s| s.keys.as_str()).collect()
}

fn on(view: View) -> TasksPanel {
    let mut panel = TasksPanel::new();
    panel.view = view;
    panel
}

#[test]
fn the_services_list_what_can_be_done_to_a_service() {
    let groups = on(View::Services).shortcuts();

    assert_eq!(
        titles(&groups),
        ["Services", "Changing the view", "In menus and prompts"]
    );
    assert_eq!(keys(&groups[0]), ["j/k PgUp/PgDn", "U", "L"]);
}

#[test]
fn the_processes_list_what_can_be_done_to_one() {
    let groups = on(View::Processes).shortcuts();

    assert_eq!(
        titles(&groups),
        ["Processes", "Changing the view", "In menus and prompts"]
    );
    assert_eq!(
        keys(&groups[0]),
        ["j/k PgUp/PgDn", "Enter", "K", "N", "a", "o"]
    );
}

#[test]
fn the_tree_lists_what_can_be_done_to_a_cgroup_and_to_a_process() {
    let groups = on(View::Cgroups).shortcuts();

    assert_eq!(
        titles(&groups),
        ["Cgroup tree", "Changing the view", "In menus and prompts"]
    );
    assert_eq!(
        keys(&groups[0]),
        [
            "j/k PgUp/PgDn",
            "Enter",
            "Space",
            "U",
            "L",
            "K",
            "N",
            "p",
            "i",
            "a",
            "o"
        ]
    );
}

#[test]
fn the_keys_that_change_the_view_are_listed_in_every_view() {
    for view in [View::Services, View::Processes, View::Cgroups] {
        let groups = on(view).shortcuts();

        let views = groups
            .iter()
            .find(|g| g.title == "Changing the view")
            .unwrap();
        assert_eq!(keys(views), ["Tab", "c", "t", "/", "s"], "{view:?}");
    }
}

#[test]
fn the_list_follows_the_view_that_is_shown() {
    let mut panel = TasksPanel::new();
    assert_eq!(panel.shortcuts()[0].title, "Services");

    panel.handle_key(KeyCode::Tab, Focus::Work);
    assert_eq!(panel.shortcuts()[0].title, "Processes");

    panel.handle_key(KeyCode::Char('c'), Focus::Work);
    assert_eq!(panel.shortcuts()[0].title, "Cgroup tree");
}

#[test]
fn every_key_has_words_and_none_is_a_missing_translation() {
    for view in [View::Services, View::Processes, View::Cgroups] {
        for group in on(view).shortcuts() {
            assert!(!group.title.contains("shortcuts."), "{}", group.title);
            for shortcut in group.shortcuts {
                assert!(
                    !shortcut.what.is_empty() && !shortcut.what.contains("shortcuts."),
                    "{view:?} {}: {:?}",
                    shortcut.keys,
                    shortcut.what
                );
            }
        }
    }
}

#[test]
fn the_letters_of_the_line_at_the_bottom_are_all_in_the_list_and_the_other_way_round() {
    // The line keeps the short version; a key on one and not on the other is drift.
    let cases = [
        (
            View::Processes,
            t!("help").into_owned(),
            &["K", "N", "a", "o", "t", "c", "/", "s"][..],
        ),
        (
            View::Services,
            t!("help_services").into_owned(),
            &["U", "L", "c", "/", "s"][..],
        ),
        (
            View::Cgroups,
            t!("help_cgroups").into_owned(),
            &["K", "N", "U", "L", "p", "i", "s", "c", "a"][..],
        ),
    ];
    for (view, line, letters) in cases {
        let listed: Vec<String> = on(view)
            .shortcuts()
            .iter()
            .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.clone()))
            .collect();
        for letter in letters {
            assert!(
                line.contains(&format!("{letter}:")) || line.contains(&format!("{letter}/")),
                "{view:?}: {letter} is not on the line {line:?}"
            );
            assert!(
                listed.iter().any(|keys| keys == letter),
                "{view:?}: {letter} is not listed: {listed:?}"
            );
        }
    }
}

#[test]
fn the_bottom_line_points_to_the_help() {
    for line in [t!("help"), t!("help_cgroups"), t!("help_services")] {
        assert!(line.contains("?: help"), "{line}");
    }
}

#[test]
fn the_words_come_in_spanish_too() {
    assert_eq!(
        t!("shortcuts.cgroups.title", locale = "es-ES"),
        "Árbol de cgroups"
    );
    assert_eq!(
        t!("shortcuts.menus.title", locale = "es-ES"),
        "En menús y avisos"
    );
}
