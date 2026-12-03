use ratatui::{Terminal, backend::TestBackend};
use sysdeck_packagekit::{Event, Info, Package, PackageId, Progress, Status};

use crate::Activity;

fn screen(activity: &mut Activity, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| activity.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn has(text: &str, wanted: &[&str]) {
    for wanted in wanted {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

fn busy() -> Activity {
    let mut activity = Activity::new("Updating 2 packages");
    activity.take(Event::Progress(Progress {
        status: Status::Downloading,
        percent: Some(42),
    }));
    for name in ["bash", "kernel"] {
        activity.take(Event::Package(Package {
            info: Info::Downloading,
            id: PackageId::parse(&format!("{name};5.2;x86_64;repo")).unwrap(),
            summary: String::new(),
        }));
    }
    activity
}

#[test]
fn the_title_the_phase_the_percentage_and_the_packages_are_shown() {
    has(
        &screen(&mut busy(), 80, 14),
        &[
            "Updating 2 packages",
            "Downloading",
            "42%",
            "bash 5.2 (x86_64)",
            "kernel 5.2 (x86_64)",
            "c: stop",
        ],
    );
}

#[test]
fn the_end_says_how_it_went_and_fills_the_bar_only_when_it_went_well() {
    let mut good = busy();
    good.finish("Updated.", true);
    has(
        &screen(&mut good, 80, 14),
        &["Updated.", "100%", "Esc: close"],
    );
    let mut bad = busy();
    bad.finish("no space left", false);
    has(&screen(&mut bad, 80, 14), &["no space left", "42%"]);
}

#[test]
fn before_anything_is_told_it_is_starting_with_an_unknown_percentage() {
    has(
        &screen(&mut Activity::new("t"), 60, 10),
        &["Starting", "\u{2026}"],
    );
}

#[test]
fn the_newest_lines_are_shown_and_older_ones_by_going_up() {
    let mut activity = busy();
    // One line of log fits: the title, phase, bar, gap and footer take the rest.
    let end = screen(&mut activity, 60, 7);
    assert!(end.contains("kernel") && !end.contains("bash"), "{end}");
    activity.scroll(1);
    let up = screen(&mut activity, 60, 7);
    assert!(up.contains("bash") && !up.contains("kernel"), "{up}");
}

#[test]
fn a_small_terminal_does_not_panic() {
    let mut activity = busy();
    for (w, h) in [(10, 3), (1, 1), (0, 0), (200, 2)] {
        // Drawn only: the test backend cannot print a screen with no columns.
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| activity.draw(f, f.area())).unwrap();
    }
}
