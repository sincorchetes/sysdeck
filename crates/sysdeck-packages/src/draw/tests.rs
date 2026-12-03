use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_packagekit::{Change, Info};
use sysdeck_panel::PanelView;

use crate::{
    job::Message,
    panel::PackagesPanel,
    testing::{act, in_repos, opened, package, press, ready},
};

const FEDORA: &str = "fedora;40;x86_64";

fn screen(panel: &mut PackagesPanel, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn has(text: &str, wanted: &[&str]) {
    for wanted in wanted {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn the_list_shows_what_is_installed_and_scrolls_with_the_cursor() {
    let mut panel = ready(FEDORA);
    has(
        &screen(&mut panel, 90, 8),
        &["Installed", "2 packages", "bash", "5.2", "zsh"],
    );
    press(&mut panel, KeyCode::End);
    let one = screen(&mut panel, 90, 3);
    assert!(one.contains("zsh") && !one.contains("bash"), "{one}");
}

#[test]
fn an_open_package_shows_its_versions_and_what_it_is() {
    let mut panel = opened(FEDORA);
    has(
        &screen(&mut panel, 100, 20),
        &[
            "Versions (2)",
            "5.2",
            "5.1",
            "installed",
            "GPL-3.0",
            "2.0 KiB",
            "https://example.org",
            "Runs commands.",
        ],
    );
}

#[test]
fn the_question_names_the_package_and_a_declarative_system_says_so() {
    let mut panel = opened(FEDORA);
    press(&mut panel, KeyCode::Char('x'));
    panel.apply(Box::new(Message::Plan {
        act: act(&Change::Remove(vec![
            package(Info::Installed, "bash", "5.2").id,
        ])),
        result: Ok(vec![package(Info::Removing, "bash", "5.2")]),
    }));
    has(
        &screen(&mut panel, 100, 20),
        &["Remove bash 5.2?", "Removes: bash", "y: yes"],
    );
    has(
        &screen(&mut ready("nixos;26.05;x86_64"), 90, 10),
        &["declarative (NixOS)"],
    );
}

#[test]
fn a_small_terminal_does_not_panic() {
    let mut panel = opened(FEDORA);
    for (width, height) in [(10, 3), (1, 1), (0, 0), (200, 2)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    }
}

#[test]
fn the_repositories_show_which_are_enabled_and_the_question_has_no_plan() {
    let mut panel = in_repos(FEDORA);
    has(
        &screen(&mut panel, 90, 10),
        &["[ ] epel", "[x] updates", "Space: enable"],
    );
    press(&mut panel, KeyCode::Char(' '));
    let asked = screen(&mut panel, 90, 16);
    has(&asked, &["Enable the repository epel?"]);
    assert!(!asked.contains("to update"), "{asked}");
}
