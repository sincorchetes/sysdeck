#![allow(clippy::unwrap_used)]

use std::sync::atomic::{AtomicU32, Ordering};

use sysdeck_compositor::reexports::calloop::EventLoop;
use sysdeck_compositor::reexports::wayland_server::Display;
use sysdeck_wm_tree::WorkspaceNumber;

use super::*;
use crate::app::App;
use crate::sync::ExplicitSync;

/// A folder of its own in the temporary one, taken away when the test ends, however it ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("sysdeck-wm-ruling-{}-{number}", std::process::id()));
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

fn floats(ruling: &Ruling, app: &str) -> bool {
    ruling.rules.actions_for(app, "").contains(&Action::Float)
}

#[test]
fn without_a_file_there_are_no_rules() {
    let folder = Folder::new();
    let mut ruling = Ruling::default();
    ruling.refresh(&folder.file());
    assert!(!floats(&ruling, "a"));
}

#[test]
fn the_file_is_read_and_read_again_when_it_changes() {
    let folder = Folder::new();
    let mut ruling = Ruling::default();
    fs::write(folder.file(), "app=a float\n").unwrap();
    ruling.refresh(&folder.file());
    assert!(floats(&ruling, "a"));
    assert!(!floats(&ruling, "b"));
    fs::write(folder.file(), "app=b float\napp=c float\n").unwrap();
    ruling.refresh(&folder.file());
    assert!(!floats(&ruling, "a"));
    assert!(floats(&ruling, "b"));
}

#[test]
fn a_file_with_a_mistake_is_ignored_whole_and_the_last_good_one_stays() {
    let folder = Folder::new();
    let mut ruling = Ruling::default();
    fs::write(folder.file(), "app=a float\n").unwrap();
    ruling.refresh(&folder.file());
    fs::write(folder.file(), "app=b float\nthis is wrong\n").unwrap();
    ruling.refresh(&folder.file());
    assert!(floats(&ruling, "a"));
    assert!(!floats(&ruling, "b"));
}

#[test]
fn a_file_that_goes_leaves_no_rules() {
    let folder = Folder::new();
    let mut ruling = Ruling::default();
    fs::write(folder.file(), "app=a float\n").unwrap();
    ruling.refresh(&folder.file());
    fs::remove_file(folder.file()).unwrap();
    ruling.refresh(&folder.file());
    assert!(!floats(&ruling, "a"));
}

#[test]
fn a_file_that_is_too_big_or_is_not_a_file_is_not_read() {
    let folder = Folder::new();
    let big = "# x\n".repeat(usize::try_from(MOST_BYTES).unwrap());
    fs::write(folder.file(), format!("app=a float\n{big}")).unwrap();
    assert!(read(&folder.file()).is_err());
    let mut ruling = Ruling::default();
    ruling.refresh(&folder.file());
    assert!(!floats(&ruling, "a"));
    let directory = folder.0.join("a-directory");
    fs::create_dir(&directory).unwrap();
    assert!(read(&directory).is_err());
}

#[test]
fn a_file_of_the_most_size_is_read() {
    let folder = Folder::new();
    let line = "app=a float\n";
    let padding = "#".repeat(usize::try_from(MOST_BYTES).unwrap() - line.len());
    fs::write(folder.file(), format!("{line}{padding}")).unwrap();
    assert!(read(&folder.file()).is_ok());
}

#[test]
fn what_was_applied_to_a_window_is_forgotten_when_it_goes() {
    let mut ruling = Ruling::default();
    assert!(ruling.applied.insert(WindowId(3)));
    assert!(!ruling.applied.insert(WindowId(3)));
    ruling.forget(WindowId(3));
    assert!(ruling.applied.insert(WindowId(3)));
}

#[test]
fn the_rule_of_tearing_is_asked_by_the_names() {
    let ruling = Ruling {
        rules: Rules::parse("app=steam_app_* tearing\n").unwrap(),
        ..Ruling::default()
    };
    assert!(ruling.tears("steam_app_730", ""));
    assert!(!ruling.tears("firefox", ""));
}

#[test]
fn nothing_is_decided_of_a_window_with_no_names_that_has_not_drawn() {
    assert!(is_unnamed("", "", false));
    assert!(!is_unnamed("", "", true));
    assert!(!is_unnamed("t", "", false));
    assert!(!is_unnamed("", "a", false));
}

#[test]
fn the_last_of_float_and_tile_decides_and_the_others_say_nothing() {
    let number = WorkspaceNumber::new(2).unwrap();
    assert_eq!(float_verdict(&[]), None);
    assert_eq!(
        float_verdict(&[
            Action::Fullscreen,
            Action::Workspace(number),
            Action::Tearing
        ]),
        None
    );
    assert_eq!(float_verdict(&[Action::Float]), Some(true));
    assert_eq!(float_verdict(&[Action::Tile]), Some(false));
    assert_eq!(float_verdict(&[Action::Float, Action::Tile]), Some(false));
    assert_eq!(
        float_verdict(&[Action::Tile, Action::Fullscreen, Action::Float]),
        Some(true)
    );
}

fn compositor() -> State {
    let events: EventLoop<'static, App> = EventLoop::try_new().unwrap();
    let display: Display<State> = Display::new().unwrap();
    let sync = ExplicitSync::new(events.handle());
    State::new(
        &display.handle(),
        events.get_signal(),
        "unused".into(),
        sync,
        events.handle(),
    )
    .unwrap()
}

#[test]
fn a_rule_sends_a_window_to_its_workspace_and_leaves_the_one_shown() {
    let mut state = compositor();
    let id = WindowId(1);
    state.desktop.open(id).unwrap();
    let three = WorkspaceNumber::new(3).unwrap();
    state.apply_once(id, &[Action::Workspace(three)]);
    assert!(state.desktop.is_occupied(three));
    assert_eq!(state.desktop.current().get(), 1);
}

#[test]
fn a_rule_makes_a_window_fill_the_screen() {
    let mut state = compositor();
    let id = WindowId(1);
    state.desktop.open(id).unwrap();
    assert!(!state.desktop.wants_fullscreen(id));
    state.apply_once(id, &[Action::Fullscreen]);
    assert!(state.desktop.wants_fullscreen(id));
}

#[test]
fn a_rule_that_only_floats_or_tears_changes_nothing_here() {
    let mut state = compositor();
    let id = WindowId(1);
    state.desktop.open(id).unwrap();
    state.apply_once(id, &[Action::Float, Action::Tile, Action::Tearing]);
    assert!(!state.desktop.wants_fullscreen(id));
    assert_eq!(state.desktop.current().get(), 1);
    assert!(!state.desktop.is_occupied(WorkspaceNumber::new(2).unwrap()));
}

#[test]
fn the_screen_is_drawn_again_only_if_a_rule_changed_something() {
    let mut state = compositor();
    let id = WindowId(1);
    state.desktop.open(id).unwrap();
    state.needs_redraw = false;
    state.apply_once(id, &[Action::Float, Action::Tearing]);
    assert!(!state.needs_redraw);
    state.apply_once(id, &[Action::Workspace(WorkspaceNumber::new(4).unwrap())]);
    assert!(state.needs_redraw);
}
