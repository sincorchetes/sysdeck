use std::{io, sync::Arc};

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    fake::{MemoryFs, dir, file},
    panel::tests::{disk, panel_on, press},
};

fn screen(panel: &mut FilesPanel, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(panel, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn home() -> (FilesPanel, Arc<MemoryFs>) {
    let disk = Arc::new(disk());
    (panel_on(&disk, "/home"), disk)
}

#[test]
fn the_header_names_the_folder_and_the_order_and_what_is_on() {
    let (mut panel, disk) = home();
    let text = screen(&mut panel, 120, 10);
    assert!(text.lines().next().unwrap().contains("/home"));
    press(&mut panel, &disk, &[KeyCode::Char('.')]);
    assert!(
        screen(&mut panel, 120, 10)
            .lines()
            .next()
            .unwrap()
            .contains("hidden")
    );
}

#[test]
fn folders_carry_a_slash_and_files_their_size() {
    let (mut panel, _) = home();
    let text = screen(&mut panel, 120, 10);
    assert!(text.contains("ana/"));
    assert!(text.contains("shortcut/"));
    assert!(text.contains("notes.txt"));
    assert!(text.contains("12 B"));
}

#[test]
fn the_folder_above_is_drawn_beside_this_one() {
    let (mut panel, _) = home();
    let text = screen(&mut panel, 120, 10);
    assert!(text.contains("etc/"));
}

#[test]
fn the_preview_shows_the_lines_of_a_file() {
    let (mut panel, disk) = home();
    press(
        &mut panel,
        &disk,
        &[KeyCode::Char('j'), KeyCode::Char('j'), KeyCode::Char('j')],
    );
    let text = screen(&mut panel, 120, 10);
    assert!(text.contains("hello"), "{text}");
}

#[test]
fn the_preview_of_a_folder_lists_its_entries() {
    let (mut panel, _) = home();
    let text = screen(&mut panel, 120, 10);
    assert!(text.contains("docs/"), "{text}");
}

#[test]
fn what_is_not_text_says_so_instead_of_showing_it() {
    let disk = Arc::new(
        MemoryFs::default()
            .folder("/d", vec![file("blob", 2048), file("big", 9)])
            .shown("/d/blob", Preview::Binary(2048))
            .shown("/d/big", Preview::Special),
    );
    let mut panel = panel_on(&disk, "/d");
    assert!(screen(&mut panel, 120, 6).contains("A socket, a pipe"));
    press(&mut panel, &disk, &[KeyCode::Char('j')]);
    assert!(screen(&mut panel, 120, 6).contains("not text"));
}

#[test]
fn a_preview_cut_short_says_there_is_more() {
    let disk = Arc::new(
        MemoryFs::default()
            .folder("/d", vec![file("long", 9)])
            .shown(
                "/d/long",
                Preview::Text {
                    lines: vec!["first".into()],
                    more: true,
                },
            ),
    );
    let mut panel = panel_on(&disk, "/d");
    assert!(
        screen(&mut panel, 120, 6).contains("first")
            && screen(&mut panel, 120, 6).contains("\u{2026}")
    );
}

#[test]
fn a_truncated_folder_says_so_in_the_footer() {
    let disk = Arc::new(
        MemoryFs::default()
            .folder("/d", vec![dir("a")])
            .truncated("/d")
            .folder("/d/a", vec![]),
    );
    let mut panel = panel_on(&disk, "/d");
    let text = screen(&mut panel, 120, 6);
    assert!(text.lines().last().unwrap().contains("5000"), "{text}");
}

#[test]
fn an_empty_folder_and_a_failed_one_are_told() {
    let disk = Arc::new(
        MemoryFs::default()
            .folder("/", vec![])
            .failing("/gone", io::ErrorKind::PermissionDenied),
    );
    let mut panel = panel_on(&disk, "/");
    assert!(screen(&mut panel, 120, 6).contains("Empty"));
    panel.enter("/gone".into());
    crate::panel::tests::pump(&mut panel, &disk);
    assert!(screen(&mut panel, 120, 6).to_lowercase().contains("denied"));
}

#[test]
fn the_footer_shows_the_mode_and_the_place_of_the_cursor() {
    let (mut panel, _) = home();
    let last = screen(&mut panel, 120, 10)
        .lines()
        .last()
        .unwrap()
        .to_owned();
    assert!(last.contains("rwx"), "{last}");
    assert!(last.contains("1/"), "{last}");
}

#[test]
fn control_characters_never_reach_the_screen() {
    assert_eq!(sanitize("a\u{1b}[31mb\n"), "a?[31mb?");
}

#[test]
fn a_long_name_is_cut_with_an_ellipsis_and_a_short_one_is_padded() {
    assert_eq!(fit("abc", 5), "abc  ");
    assert_eq!(fit("abcdefgh", 5), "abc\u{2026} ");
}
