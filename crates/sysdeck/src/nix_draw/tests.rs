use ratatui::{Terminal, backend::TestBackend};

use super::*;

fn screen(modal: &mut NixModal) -> String {
    let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
    terminal.draw(|frame| draw(frame, "System", modal)).unwrap();
    terminal.backend().to_string()
}

#[test]
fn the_lines_are_shown_with_how_to_copy_them_and_then_that_they_were() {
    let mut modal = NixModal::default();
    modal.open(Some("networking.hostName = \"box\";\n".into()), None);
    let text = screen(&mut modal);
    for wanted in [
        "NixOS",
        "System",
        "networking.hostName = \"box\";",
        "y: copy",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
    modal.handle_key(crossterm::event::KeyCode::Char('y'));
    assert!(screen(&mut modal).contains("Copied"));
}

#[test]
fn a_panel_with_nothing_says_so() {
    let mut modal = NixModal::default();
    modal.open(None, None);
    assert!(screen(&mut modal).contains("no NixOS configuration"));
}

#[test]
fn closed_it_draws_nothing() {
    let mut modal = NixModal::default();
    assert!(!screen(&mut modal).contains("NixOS"));
}

#[test]
fn the_reason_of_the_panel_is_shown_in_place_of_the_general_answer() {
    let mut modal = NixModal::default();
    modal.open(None, Some("The brightness is kept by systemd.".into()));
    let text = screen(&mut modal);
    assert!(text.contains("kept by systemd"), "{text}");
    assert!(!text.contains("no NixOS configuration"));
}
