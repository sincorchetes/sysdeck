use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::testing::{loaded, press};
use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

fn screen(panel: &mut DisplayPanel, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_screens_and_the_keyboard_are_drawn_each_with_a_bar_and_its_percent() {
    let mut panel = loaded();
    let text = screen(&mut panel, 120, 20);
    for wanted in [
        "Screen brightness",
        "intel_backlight (raw)",
        " 50 %",
        "48000/96000",
        "Keyboard",
        "asus::kbd_backlight",
        " 33 %",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
    assert!(text.contains(&"\u{2588}".repeat(15)), "half a bar of 30");
}

#[test]
fn a_full_light_has_a_full_bar_and_an_empty_one_an_empty_bar() {
    assert_eq!(bar(100), "\u{2588}".repeat(BAR));
    assert_eq!(bar(0), "\u{2591}".repeat(BAR));
    assert_eq!(bar(500).chars().count(), BAR, "never wider than the bar");
}

#[test]
fn a_machine_with_no_light_says_so_and_a_failure_and_the_wait_are_told() {
    let mut panel = DisplayPanel::new();
    assert!(screen(&mut panel, 100, 6).contains("Reading the lights"));
    panel.status = Load::Ready(vec![]);
    assert!(screen(&mut panel, 150, 6).contains("No screen or keyboard backlight"));
    panel.status = Load::Failed("no bus".into());
    assert!(screen(&mut panel, 100, 6).contains("no bus"));
}

#[test]
fn a_notice_and_work_in_progress_are_told_below_the_lights() {
    let mut panel = loaded();
    panel.pending = 1;
    assert!(screen(&mut panel, 120, 20).contains("Working..."));
    press(&mut panel, KeyCode::Char('r'));
    panel.pending = 0;
    panel.notice = Some("nope".into());
    assert!(screen(&mut panel, 120, 20).contains("nope"));
}

#[test]
fn a_terminal_too_small_does_not_panic() {
    let mut panel = loaded();
    for (w, h) in [(10, 3), (30, 1), (1, 1), (0, 0)] {
        let _ = screen(&mut panel, w, h);
    }
}

#[test]
fn the_color_is_drawn_below_the_screens_and_its_form_over_them() {
    let folder = crate::color::form::tests::Folder::new();
    let mut panel = loaded();
    panel.color = crate::color::Color::at(Some(folder.0.join("color")));
    let text = screen(&mut panel, 120, 30);
    assert!(text.contains("Night light off"), "{text}");
    press(&mut panel, KeyCode::Char('c'));
    let text = screen(&mut panel, 120, 30);
    for wanted in ["Day temperature", "Night temperature", "Change takes"] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}
