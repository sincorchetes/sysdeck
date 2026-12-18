use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::PanelView;

use crate::{
    fixtures::{TestDir, drawn, press, typed},
    load::{Row, Unusable},
    panel::MimePanel,
};
use crossterm::event::KeyCode;

fn screen(panel: &mut MimePanel, width: u16, height: u16) -> String {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

#[test]
fn the_types_are_grouped_by_category_with_their_description_and_application() {
    let text = screen(&mut drawn(), 140, 16);
    for needle in [
        "AUDIO",
        "IMAGE",
        "TEXT",
        "audio/mpeg",
        "image/png",
        "HTML document",
    ] {
        assert!(text.contains(needle), "{needle}\n{text}");
    }
    assert_eq!(
        text.matches("TEXT").count(),
        1,
        "one heading for text/html and text/plain"
    );
    assert!(
        text.contains("Browser ~"),
        "the first candidate is marked\n{text}"
    );
    assert!(text.contains("Viewer ~"), "{text}");
    assert!(text.contains("Editor "), "{text}");
    assert!(!text.contains("Editor ~"), "{text}");
    assert!(text.contains("Press / to filter"), "{text}");
    assert!(text.contains("~ = the first candidate"), "{text}");
}

#[test]
fn a_type_with_no_application_shows_a_dash() {
    let text = screen(&mut drawn(), 140, 16);
    let line = text.lines().find(|l| l.contains("audio/mpeg")).unwrap();
    assert!(line.contains(" - "), "{line}");
}

#[test]
fn the_file_that_is_written_is_shown() {
    let dir = TestDir::new();
    let mut panel = drawn();
    panel.dirs = Some(dir.layout());
    let text = screen(&mut panel, 160, 8);
    let file = dir.layout().user_file().display().to_string();
    assert!(text.contains(&file), "{text}");
}

#[test]
fn the_filter_is_shown_while_it_is_typed_and_after_it_is_applied() {
    let mut panel = drawn();
    press(&mut panel, &[KeyCode::Char('/')]);
    press(&mut panel, &typed("png"));
    let typing = screen(&mut panel, 140, 12);
    assert!(typing.contains("/png"), "{typing}");
    press(&mut panel, &[KeyCode::Enter]);
    let applied = screen(&mut panel, 140, 12);
    assert!(applied.contains("Filter: png"), "{applied}");
    assert!(
        applied.contains("image/png") && !applied.contains("audio/mpeg"),
        "{applied}"
    );
    press(&mut panel, &typed("/"));
    press(&mut panel, &[KeyCode::Esc]);
    press(&mut panel, &typed("/zzz"));
    press(&mut panel, &[KeyCode::Enter]);
    assert!(screen(&mut panel, 140, 12).contains("No type matches"));
}

#[test]
fn what_comes_from_the_files_is_drawn_without_control_characters_and_cut() {
    let mut panel = drawn();
    let long = "x".repeat(500);
    let bad = Row {
        name: "a/\u{1b}]52;c;AAAA\u{7}b".into(),
        description: format!("one\u{1b}[2Jtwo{long}"),
        default: Some("App\u{0}Name".into()),
        explicit: true,
    };
    panel.now.as_mut().unwrap().as_mut().unwrap().rows = vec![bad];
    panel.refilter(None);
    let text = screen(&mut panel, 300, 8);
    assert!(!text.contains('\u{1b}') && !text.contains('\u{7}') && !text.contains('\u{0}'));
    assert!(text.contains("one [2Jtwo"), "{text}");
    assert!(!text.contains(&"x".repeat(200)), "{text}");
    assert!(text.contains("x"));
}

#[test]
fn a_file_that_cannot_be_used_is_told_with_its_path() {
    let mut panel = drawn();
    panel.now = Some(Err(Unusable {
        path: "/home/u/.config/mimeapps.list".into(),
        why: "file is not valid text".into(),
    }));
    panel.refilter(None);
    let text = screen(&mut panel, 160, 8);
    assert!(
        text.contains("/home/u/.config/mimeapps.list cannot be used: file is not valid text"),
        "{text}"
    );
}

#[test]
fn before_the_first_answer_and_without_a_home_the_panel_says_so() {
    let mut waiting = MimePanel::new(Some(TestDir::new().layout()));
    assert!(screen(&mut waiting, 100, 6).contains("Reading the MIME types"));
    let mut nowhere = MimePanel::new(None);
    assert!(screen(&mut nowhere, 100, 6).contains("There is no home folder"));
}

#[test]
fn the_notice_is_drawn_on_the_last_line() {
    let mut panel = drawn();
    panel.notice = Some(("It worked".into(), true));
    let text = screen(&mut panel, 100, 10);
    assert!(text.lines().last().unwrap().contains("It worked"), "{text}");
}

#[test]
fn the_picker_is_a_box_with_the_apps_and_the_cursor() {
    let mut panel = drawn();
    press(&mut panel, &[KeyCode::End, KeyCode::Char('a')]);
    let text = screen(&mut panel, 100, 14);
    assert!(text.contains("Add an application to text/plain"), "{text}");
    assert!(text.contains("Editor"), "{text}");
    press(&mut panel, &[KeyCode::Esc, KeyCode::Up, KeyCode::Enter]);
    let text = screen(&mut panel, 100, 14);
    assert!(text.contains("Default application for text/html"), "{text}");
    assert!(
        text.contains("Browser") && text.contains("Editor"),
        "{text}"
    );
    press(&mut panel, &[KeyCode::Esc, KeyCode::Char('d')]);
    assert!(screen(&mut panel, 100, 14).contains("Remove an application from text/html"));
}

#[test]
fn a_long_list_follows_the_cursor_and_a_tiny_screen_does_not_panic() {
    let mut panel = drawn();
    press(&mut panel, &[KeyCode::End]);
    let text = screen(&mut panel, 100, 6);
    assert!(text.contains("text/plain"), "{text}");
    for (w, h) in [(1, 1), (10, 3), (30, 5)] {
        press(&mut panel, &[KeyCode::Enter]);
        screen(&mut panel, w, h);
        press(&mut panel, &[KeyCode::Esc]);
    }
}

#[test]
fn a_picker_longer_than_the_screen_shows_the_cursor() {
    let mut panel = drawn();
    press(
        &mut panel,
        &[KeyCode::Down, KeyCode::Down, KeyCode::Char('a')],
    );
    press(&mut panel, &[KeyCode::Down]);
    let text = screen(&mut panel, 60, 4);
    assert!(text.contains("Editor"), "{text}");
}

#[test]
fn only_the_row_under_the_cursor_is_highlighted() {
    rust_i18n::set_locale("en-US");
    let mut panel = drawn();
    press(&mut panel, &[KeyCode::Down]);
    let mut terminal = Terminal::new(TestBackend::new(100, 12)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let background = |name: &str| {
        let row = (0..12)
            .find(|&y| {
                let line: String = (0..100).map(|x| buffer[(x, y)].symbol()).collect();
                line.contains(name)
            })
            .unwrap();
        buffer[(50, row)].bg
    };
    assert_eq!(background("image/png"), sysdeck_panel::palette::surface());
    assert_ne!(background("audio/mpeg"), sysdeck_panel::palette::surface());
    assert_ne!(background("text/html"), sysdeck_panel::palette::surface());
}
