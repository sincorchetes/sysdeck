use std::fs;

use super::form::tests::{Folder, press, profile, type_text};
use super::*;

fn names() -> Vec<String> {
    vec!["DP-1".into()]
}

fn color_in(folder: &Folder) -> (Color, PathBuf) {
    let path = folder.0.join("sysdeck").join("color");
    (Color::at(Some(path.clone())), path)
}

#[test]
fn with_no_folder_the_form_does_not_open() {
    let mut color = Color::at(None);
    color.open(&names());
    assert!(!color.is_open());
    let notice = color
        .lines()
        .into_iter()
        .map(|l| l.to_string())
        .collect::<Vec<_>>();
    assert!(
        notice.iter().any(|line| *line == t!("color_no_folder")),
        "{notice:?}"
    );
}

#[test]
fn the_form_opens_and_escape_closes_it_without_writing() {
    let folder = Folder::new();
    let (mut color, path) = color_in(&folder);
    color.open(&names());
    assert!(color.is_open());
    color.key(KeyCode::Esc, &names());
    assert!(!color.is_open());
    assert!(!path.exists());
}

#[test]
fn what_is_asked_and_confirmed_is_written_for_the_compositor() {
    let folder = Folder::new();
    let (mut color, path) = color_in(&folder);
    color.open(&names());
    // The night light on, then Enter asks, and y confirms.
    color.key(KeyCode::Right, &names());
    color.key(KeyCode::Enter, &names());
    assert!(color.is_open(), "it waits for the yes");
    assert!(!path.exists());
    color.key(KeyCode::Char('y'), &names());
    assert!(!color.is_open());
    assert!(read(&path).unwrap().night.enabled);
    assert!(
        color
            .lines()
            .iter()
            .any(|l| l.to_string().contains(&t!("color_saved").to_string()))
    );
}

#[test]
fn any_other_answer_keeps_the_form_and_writes_nothing() {
    let folder = Folder::new();
    let (mut color, path) = color_in(&folder);
    color.open(&names());
    color.key(KeyCode::Enter, &names());
    color.key(KeyCode::Char('n'), &names());
    assert!(color.is_open());
    assert!(!path.exists());
}

#[test]
fn what_is_refused_is_not_asked_nor_written() {
    let folder = Folder::new();
    let (mut color, path) = color_in(&folder);
    color.open(&names());
    for _ in 0..FIXED_ROWS_BEFORE_PROFILE {
        color.key(KeyCode::Down, &names());
    }
    type_text(color.form.as_mut().unwrap(), "relative.icc");
    color.key(KeyCode::Enter, &names());
    color.key(KeyCode::Char('y'), &names());
    assert!(color.is_open());
    assert!(!path.exists());
}

/// The rows before the profile of the first monitor.
const FIXED_ROWS_BEFORE_PROFILE: usize = 6;

#[test]
fn a_profile_that_is_used_is_written_with_its_monitor() {
    let folder = Folder::new();
    let icc = folder.file("screen.icc", &profile());
    let (mut color, path) = color_in(&folder);
    color.open(&names());
    press(
        color.form.as_mut().unwrap(),
        &[KeyCode::Down; FIXED_ROWS_BEFORE_PROFILE],
    );
    type_text(color.form.as_mut().unwrap(), &icc);
    color.key(KeyCode::Enter, &names());
    color.key(KeyCode::Char('y'), &names());
    assert_eq!(read(&path).unwrap().profile_of("DP-1"), Some(icc.as_str()));
}

#[test]
fn the_file_is_read_again_when_it_is_opened_and_when_the_panel_is() {
    let folder = Folder::new();
    let (mut color, path) = color_in(&folder);
    let mut wish = Wish::default();
    wish.night.enabled = true;
    write(&path, &wish).unwrap();
    assert!(
        color
            .lines()
            .iter()
            .any(|l| l.to_string() == format!("  {}", t!("night_off")))
    );
    color.load();
    assert!(
        color
            .lines()
            .iter()
            .any(|l| l.to_string().contains("22:00"))
    );
    wish.night.enabled = false;
    write(&path, &wish).unwrap();
    color.open(&names());
    assert!(!color.form.as_ref().unwrap().toggled(0));
}

#[test]
fn a_file_that_cannot_be_read_is_said_and_the_form_still_opens_with_nothing_wanted() {
    let folder = Folder::new();
    let (mut color, path) = color_in(&folder);
    fs::create_dir_all(&path).unwrap();
    color.open(&names());
    assert!(color.is_open());
    assert!(
        color
            .lines()
            .iter()
            .any(|l| l.to_string().contains("could not be read")
                || l.to_string().contains("No se pudo leer"))
    );
}
