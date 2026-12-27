use super::*;
use crate::chooser::choice::Item;
use crate::sharer::Wanted;
use sysdeck_capture::Screen;

const SCREENS: Wanted = Wanted {
    pointer: false,
    screens: true,
    windows: false,
    multiple: false,
    picture: false,
};

fn choice() -> Choice {
    let screen = |name: &str| Screen {
        name: name.to_owned(),
        position: (0, 0),
        size: (2560, 1440),
    };
    Choice::new(vec![
        Item::Screen(screen("DP-1")),
        Item::Screen(screen("HDMI-A-1")),
    ])
    .unwrap()
}

fn text(lines: &[(String, Role)]) -> Vec<&str> {
    lines.iter().map(|(text, _)| text.as_str()).collect()
}

#[test]
fn the_window_names_the_program_and_lists_every_screen_with_the_one_chosen_marked() {
    rust_i18n::set_locale("en-US");
    let untouched = words("org.example.Meet", &choice(), SCREENS);
    assert!(
        untouched.iter().all(|(_, role)| *role != Role::Chosen),
        "nothing waits until the user points at one"
    );
    assert!(text(&untouched).contains(&"○ 1  DP-1  2560x1440"));
    let mut pointed = choice();
    pointed.handle(crate::chooser::choice::Key::Number(1));
    let lines = words("org.example.Meet", &pointed, SCREENS);
    let shown = text(&lines);
    assert!(shown[1].starts_with("org.example.Meet wants to see your screen"));
    assert!(shown.contains(&"● 1  DP-1  2560x1440"));
    assert!(shown.contains(&"○ 2  HDMI-A-1  2560x1440"));
    let chosen: Vec<_> = lines.iter().filter(|(_, r)| *r == Role::Chosen).collect();
    assert_eq!(chosen.len(), 1);
}

#[test]
fn the_first_line_says_whether_a_screen_a_window_or_either_is_asked() {
    rust_i18n::set_locale("en-US");
    let asked = |screens, windows| {
        let wanted = Wanted {
            pointer: false,
            screens,
            windows,
            multiple: false,
            picture: false,
        };
        asks("x", wanted)
    };
    assert!(asked(true, false).contains("your screen."));
    assert!(asked(false, true).contains("a window."));
    assert!(asked(true, true).contains("screen or a window"));
}

#[test]
fn a_program_with_no_name_is_called_a_program() {
    rust_i18n::set_locale("en-US");
    for name in ["", "  ", "\u{7}\n"] {
        let lines = words(name, &choice(), SCREENS);
        assert!(text(&lines)[1].starts_with("A program wants"));
    }
}

#[test]
fn what_comes_from_outside_has_no_control_characters_and_an_end() {
    let long = format!("a\u{1b}[31m{}", "b".repeat(500));
    let cleaned = clean(&long);
    assert!(!cleaned.contains('\u{1b}'));
    assert_eq!(cleaned.chars().count(), LONGEST);
    assert_eq!(clean("a\nb\tc"), "abc");
}

#[test]
fn the_screens_say_their_own_name_cleaned() {
    rust_i18n::set_locale("en-US");
    let screen = Screen {
        name: "DP\u{1b}-1".to_owned(),
        position: (0, 0),
        size: (1, 2),
    };
    let mut only = Choice::new(vec![Item::Screen(screen)]).unwrap();
    only.handle(crate::chooser::choice::Key::Down);
    let lines = words("x", &only, SCREENS);
    assert!(text(&lines).contains(&"● 1  DP-1  1x2"));
}

#[test]
fn with_several_each_line_says_whether_it_is_marked_and_the_help_says_how() {
    rust_i18n::set_locale("en-US");
    let mut choice = choice().several(true);
    choice.handle(crate::chooser::choice::Key::Number(1));
    choice.handle(crate::chooser::choice::Key::Space);
    let lines = words("x", &choice, SCREENS);
    let shown = text(&lines);
    assert!(shown.contains(&"●[x] 1  DP-1  2560x1440"));
    assert!(shown.contains(&"○[ ] 2  HDMI-A-1  2560x1440"));
    assert!(shown.last().unwrap().contains("Space: mark"));
    let single = words("x", &self::choice(), SCREENS);
    assert!(!text(&single).last().unwrap().contains("Space"));
}
