use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_packagekit::{Change, Info};
use sysdeck_panel::PanelView;

use sysdeck_core::daemon::NewRepository;

use crate::{
    act::Act,
    job::Message,
    panel::{PackagesPanel, Stage},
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
        &[
            "Repositories: 2",
            "[ ] epel",
            "[x] updates",
            "Space: enable",
            "n: add",
        ],
    );
    press(&mut panel, KeyCode::Char(' '));
    let asked = screen(&mut panel, 90, 16);
    has(&asked, &["Enable the repository epel?"]);
    assert!(!asked.contains("to update"), "{asked}");
}

#[test]
fn the_whole_fingerprint_is_seen_before_saying_yes_even_in_a_narrow_terminal() {
    const PRINT: &str = "4B50 3113 DDB5 3983 59B1 F72C DACB C529 0EAC 44F5";
    let mut panel = in_repos(FEDORA);
    panel.stage = Stage::Confirming(
        Act::AddRepo {
            new: NewRepository {
                name: "acme".into(),
                url: format!("https://packages.example.org/{}", "path/".repeat(30)),
                suite: String::new(),
                components: vec![],
                signed_metadata: true,
                key: vec![],
            },
            fingerprint: PRINT.into(),
        },
        None,
    );
    for width in [60, 80] {
        let text = screen(&mut panel, width, 24);
        has(&text, &["4B50 3113", "0EAC", "44F5", "y: yes"]);
    }
}

#[test]
fn marked_packages_show_their_box_the_count_and_their_names_in_the_question() {
    let mut panel = ready(FEDORA);
    press(&mut panel, KeyCode::Char(' '));
    press(&mut panel, KeyCode::Char(' '));
    has(
        &screen(&mut panel, 90, 10),
        &["[x] ", "bash", "zsh", "2 marked"],
    );
    press(&mut panel, KeyCode::Char('x'));
    let Stage::Planning(act) = panel.stage.clone() else {
        panic!("a plan was expected: {:?}", panel.stage);
    };
    panel.apply(Box::new(Message::Plan {
        act,
        result: Ok(vec![]),
    }));
    has(
        &screen(&mut panel, 90, 20),
        &["Remove 2 packages?", "bash, zsh", "y: yes"],
    );
}
