#![allow(clippy::unwrap_used)]

use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};

use sysdeck_wm_tree::{Direction, Layout, WorkspaceNumber};

use super::words::{LONGEST_WORD, MOST_WORDS, split};
use super::*;

/// A folder of its own in the temporary one, taken away when the test ends, however it ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("sysdeck-wm-conf-{}-{number}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self) -> PathBuf {
        self.0.join(FILE)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn mods(ctrl: bool, shift: bool, alt: bool, logo: bool) -> ModifiersState {
    ModifiersState {
        ctrl,
        shift,
        alt,
        logo,
        ..ModifiersState::default()
    }
}

fn alt() -> ModifiersState {
    mods(false, false, true, false)
}

fn conf(text: &str) -> WmConf {
    WmConf::parse(text).unwrap()
}

fn mistakes(text: &str) -> Vec<(usize, String)> {
    WmConf::parse(text)
        .unwrap_err()
        .into_iter()
        .map(|problem| (problem.line, problem.what))
        .collect()
}

#[test]
fn a_line_is_words_with_quotes_for_a_word_that_has_spaces_and_nothing_expanded() {
    assert_eq!(split("a  b\tc").unwrap(), ["a", "b", "c"]);
    assert_eq!(
        split(r#"exec foo "two words" "a \"q\" \\" ~ $HOME *"#).unwrap(),
        ["exec", "foo", "two words", r#"a "q" \"#, "~", "$HOME", "*"]
    );
    assert_eq!(
        split(r#""" x"#).unwrap(),
        ["", "x"],
        "an empty word is a word"
    );
    assert!(split("").unwrap().is_empty());
}

#[test]
fn what_cannot_be_a_line_is_refused() {
    assert!(split("a \"b").is_err(), "a quote not closed");
    assert!(
        split("a \"b\\n\"").is_err(),
        "a backslash goes before a quote or a backslash"
    );
    assert!(split("a\u{1b}[2J").is_err(), "a control character");
    assert!(split(&vec!["w"; MOST_WORDS + 1].join(" ")).is_err());
    assert!(split(&vec!["w"; MOST_WORDS].join(" ")).is_ok());
    assert!(split(&"x".repeat(LONGEST_WORD + 1)).is_err());
    assert!(split(&"x".repeat(LONGEST_WORD)).is_ok());
}

#[test]
fn a_combo_names_modifiers_and_a_key_with_no_regard_to_case() {
    assert_eq!(
        Combo::parse("MOD+Shift+return"),
        Combo::parse("mod+shift+Return")
    );
    assert_ne!(Combo::parse("mod+q"), Combo::parse("mod+shift+q"));
    assert!(Combo::parse("XF86AudioMute").is_ok() && Combo::parse("ctrl+shift+p").is_ok());
    for bad in ["", "+", "mod+", "hyper+q", "mod+nonsuchkey", "mod++q"] {
        assert!(Combo::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn mod_is_alt_nested_and_super_on_the_bare_screen() {
    let q = Keysym::q;
    let wants = Combo::parse("mod+q").unwrap();
    assert!(Combo::held(&alt(), false, q).contains(&wants));
    assert!(!Combo::held(&mods(false, false, false, true), false, q).contains(&wants));
    assert!(Combo::held(&mods(false, false, false, true), true, q).contains(&wants));
    assert!(!Combo::held(&alt(), true, q).contains(&wants));
}

#[test]
fn the_physical_keys_are_named_as_they_are_and_not_confused_with_mod() {
    let q = Keysym::q;
    let super_q = Combo::parse("super+q").unwrap();
    assert!(Combo::held(&mods(false, false, false, true), false, q).contains(&super_q));
    let alt_q = Combo::parse("alt+q").unwrap();
    assert!(Combo::held(&alt(), true, q).contains(&alt_q));
    let held = Combo::held(&mods(true, false, false, false), false, q);
    assert!(held.contains(&Combo::parse("ctrl+q").unwrap()));
    assert!(!held.contains(&Combo::parse("q").unwrap()), "ctrl is held");
}

#[test]
fn a_binding_unbinding_or_command_is_read_and_a_comment_or_blank_is_nothing() {
    let file = conf(
        "# my shortcuts\n\nbind mod+Return exec foot --title \"my term\"\nbind ctrl+shift+p session\nunbind mod+r\n",
    );
    assert_eq!(
        file.find(&alt(), false, Keysym::Return),
        Found::Bound(Action::Exec(0))
    );
    assert_eq!(
        file.command(0).unwrap(),
        ["foot", "--title", "my term"].map(str::to_owned)
    );
    assert_eq!(
        file.find(&mods(true, true, false, false), false, Keysym::p),
        Found::Bound(Action::Session)
    );
    assert_eq!(file.find(&alt(), false, Keysym::r), Found::Unbound);
    assert_eq!(file.find(&alt(), false, Keysym::x), Found::Nothing);
}

#[test]
fn the_last_line_about_a_combo_is_the_one_that_stands() {
    let file = conf(
        "bind mod+x lock\nunbind mod+x\nbind mod+y lock\nbind mod+y close\nunbind mod+z\nbind mod+z float\n",
    );
    assert_eq!(file.find(&alt(), false, Keysym::x), Found::Unbound);
    assert_eq!(
        file.find(&alt(), false, Keysym::y),
        Found::Bound(Action::Close)
    );
    assert_eq!(
        file.find(&alt(), false, Keysym::z),
        Found::Bound(Action::Float)
    );
}

#[test]
fn every_action_of_the_list_is_understood_with_its_arguments() {
    let acts = |text: &str| conf(text).find(&alt(), false, Keysym::x);
    let number = |n| WorkspaceNumber::new(n).unwrap();
    assert_eq!(
        acts("bind mod+x focus left"),
        Found::Bound(Action::Focus(Direction::Left))
    );
    assert_eq!(
        acts("bind mod+x move down"),
        Found::Bound(Action::Move(Direction::Down))
    );
    assert_eq!(
        acts("bind mod+x resize up"),
        Found::Bound(Action::Resize(Direction::Up))
    );
    assert_eq!(
        acts("bind mod+x workspace 10"),
        Found::Bound(Action::Show(number(10)))
    );
    assert_eq!(
        acts("bind mod+x move-to-workspace 3"),
        Found::Bound(Action::SendTo(number(3)))
    );
    assert_eq!(
        acts("bind mod+x layout tabbed"),
        Found::Bound(Action::Layout(Layout::Tabbed))
    );
    assert_eq!(
        acts("bind mod+x screenshot window"),
        Found::Bound(Action::Screenshot(crate::shot::Shot::Window))
    );
    for (word, action) in [
        ("terminal", Action::Terminal),
        ("launcher", Action::Launcher),
        ("session", Action::Session),
        ("lock", Action::Lock),
        ("close", Action::Close),
        ("float", Action::Float),
        ("fullscreen", Action::Fullscreen),
        ("scratchpad", Action::Scratchpad),
        ("quit", Action::Quit),
        ("next-layout", Action::NextLayout),
    ] {
        assert_eq!(
            acts(&format!("bind mod+x {word}")),
            Found::Bound(action),
            "{word}"
        );
    }
}

#[test]
fn every_mistake_is_told_with_its_line_and_nothing_of_the_file_is_used() {
    let found = mistakes(
        "bind mod+x lock\nbind mod+y teleport\nbind mod+z workspace 11\nfly away\nbind mod+q\nbind hyper+q lock\nbind mod+w lock now\nunbind\nbind mod+v exec\n",
    );
    let lines: Vec<usize> = found.iter().map(|(line, _)| *line).collect();
    assert_eq!(lines, [2, 3, 4, 5, 6, 7, 8, 9]);
    assert!(
        found
            .first()
            .is_some_and(|(_, what)| what.contains("teleport"))
    );
    assert!(found.get(2).is_some_and(|(_, what)| what.contains("fly")));
}

#[test]
fn the_number_of_bindings_is_bounded() {
    let many: String = (0..=MOST_BINDINGS).map(|_| "bind mod+x lock\n").collect();
    assert!(
        mistakes(&many)
            .iter()
            .any(|(_, what)| what.contains("more than"))
    );
    let fits: String = (0..MOST_BINDINGS).map(|_| "bind mod+x lock\n").collect();
    assert!(WmConf::parse(&fits).is_ok());
    assert!(!mistakes(&format!("bind mod+x exec {}\n", "a".repeat(LONGEST_LINE))).is_empty());
}

#[test]
fn the_file_is_read_when_it_changes_and_not_looked_at_again_at_once() {
    let folder = Folder::new();
    let mut loaded = Loaded::default();
    fs::write(folder.file(), "bind mod+x lock\n").unwrap();
    loaded.refresh(&folder.file());
    assert_eq!(
        loaded.conf().find(&alt(), false, Keysym::x),
        Found::Bound(Action::Lock)
    );
    fs::write(folder.file(), "bind mod+x close\nbind mod+y lock\n").unwrap();
    loaded.refresh(&folder.file());
    assert_eq!(
        loaded.conf().find(&alt(), false, Keysym::x),
        Found::Bound(Action::Lock),
        "looked at a moment ago: not again yet"
    );
    loaded.looked = None;
    loaded.refresh(&folder.file());
    assert_eq!(
        loaded.conf().find(&alt(), false, Keysym::x),
        Found::Bound(Action::Close)
    );
}

#[test]
fn a_file_with_a_mistake_leaves_the_one_of_before_and_a_file_that_is_gone_leaves_nothing() {
    let folder = Folder::new();
    let mut loaded = Loaded::default();
    fs::write(folder.file(), "bind mod+x lock\n").unwrap();
    loaded.refresh(&folder.file());
    fs::write(folder.file(), "bind mod+x lock\nbind nonsense\n").unwrap();
    loaded.looked = None;
    loaded.refresh(&folder.file());
    assert_eq!(
        loaded.conf().find(&alt(), false, Keysym::x),
        Found::Bound(Action::Lock)
    );
    fs::remove_file(folder.file()).unwrap();
    loaded.looked = None;
    loaded.refresh(&folder.file());
    assert_eq!(loaded.conf().find(&alt(), false, Keysym::x), Found::Nothing);
}

#[test]
fn a_file_that_is_too_big_or_not_a_file_is_not_read() {
    let folder = Folder::new();
    let mut loaded = Loaded::default();
    let big =
        "# ".to_owned() + &"x".repeat(crate::rules::MOST_BYTES as usize) + "\nbind mod+x lock\n";
    fs::write(folder.file(), big).unwrap();
    loaded.refresh(&folder.file());
    assert_eq!(loaded.conf().find(&alt(), false, Keysym::x), Found::Nothing);
    fs::remove_file(folder.file()).unwrap();
    fs::create_dir(folder.file()).unwrap();
    loaded.looked = None;
    loaded.refresh(&folder.file());
    assert_eq!(loaded.conf().find(&alt(), false, Keysym::x), Found::Nothing);
}
