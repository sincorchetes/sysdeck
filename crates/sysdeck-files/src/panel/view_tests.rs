//! Hidden files, the filter, the order and going to a path.

use super::{
    tests::{disk, names, panel_on, press, pump, typed, under},
    *,
};

fn home() -> (FilesPanel, Arc<crate::fake::MemoryFs>) {
    let disk = Arc::new(disk());
    (panel_on(&disk, "/home"), disk)
}

#[test]
fn the_dot_shows_and_hides_the_files_that_start_with_a_dot() {
    let (mut panel, disk) = home();
    assert!(!names(&panel).contains(&".bashrc".to_owned()));
    press(&mut panel, &disk, &[KeyCode::Char('.')]);
    assert!(names(&panel).contains(&".bashrc".to_owned()));
    press(&mut panel, &disk, &[KeyCode::Char('.')]);
    assert!(!names(&panel).contains(&".bashrc".to_owned()));
}

#[test]
fn hiding_the_file_under_the_cursor_moves_the_cursor_to_one_that_is_shown() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[KeyCode::Char('.'), KeyCode::End]);
    assert_eq!(under(&panel), "notes.txt");
    press(&mut panel, &disk, &[KeyCode::Char('k')]);
    assert_eq!(under(&panel), ".bashrc");
    press(&mut panel, &disk, &[KeyCode::Char('.')]);
    assert_eq!(under(&panel), "ana", "the first one that is shown");
}

#[test]
fn the_slash_opens_a_box_that_takes_every_key_and_the_filter_ignores_case() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[KeyCode::Char('/')]);
    assert!(panel.captures_text());
    typed(&mut panel, &disk, "NO");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(!panel.captures_text());
    assert_eq!(names(&panel), ["notes.txt"]);
    assert_eq!(under(&panel), "notes.txt");
    assert_eq!(panel.filter, "NO");
}

#[test]
fn f_clears_the_filter_and_escape_gives_up_typing_without_changing_it() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[KeyCode::Char('/')]);
    typed(&mut panel, &disk, "bob");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert_eq!(names(&panel), ["bob"]);
    press(&mut panel, &disk, &[KeyCode::Char('/'), KeyCode::Esc]);
    assert_eq!(panel.filter, "bob");
    press(&mut panel, &disk, &[KeyCode::Char('f')]);
    assert!(panel.filter.is_empty());
    assert_eq!(names(&panel).len(), 4);
}

#[test]
fn a_filter_that_matches_nothing_leaves_nothing_to_select_or_preview() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[KeyCode::Char('/')]);
    typed(&mut panel, &disk, "zzz");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(panel.visible().is_empty() && panel.current().is_none());
    assert_eq!(panel.preview, Preview::Nothing);
}

#[test]
fn the_filter_keeps_the_cursor_where_it_is_while_that_still_matches() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[KeyCode::Char('j')]);
    assert_eq!(under(&panel), "bob");
    press(&mut panel, &disk, &[KeyCode::Char('/')]);
    typed(&mut panel, &disk, "o");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert_eq!(under(&panel), "bob");
}

#[test]
fn s_cycles_the_order_and_the_folders_stay_first() {
    let disk = Arc::new(disk());
    let mut panel = panel_on(&disk, "/home/ana");
    assert_eq!(names(&panel), ["docs", "a.txt", "b.md"]);
    press(&mut panel, &disk, &[KeyCode::Char('s')]);
    assert_eq!(panel.sort, crate::model::Sort::Size);
    assert_eq!(
        names(&panel),
        ["docs", "b.md", "a.txt"],
        "the biggest first"
    );
    press(&mut panel, &disk, &[KeyCode::Char('s'), KeyCode::Char('s')]);
    assert_eq!(panel.sort, crate::model::Sort::Name);
}

#[test]
fn g_goes_to_a_path_absolute_relative_or_from_home() {
    let (mut panel, disk) = home();
    for (typed_path, expected) in [
        ("/etc", "/etc"),
        ("ana/docs", "/home/ana/docs"),
        ("/home/./ana/../bob", "/home/bob"),
    ] {
        let (mut panel2, disk2) = (panel_on(&disk, "/home"), disk.clone());
        press(&mut panel2, &disk2, &[KeyCode::Char('g')]);
        assert!(panel2.captures_text());
        typed(&mut panel2, &disk2, typed_path);
        press(&mut panel2, &disk2, &[KeyCode::Enter]);
        assert_eq!(panel2.folder, PathBuf::from(expected), "{typed_path}");
    }
    press(&mut panel, &disk, &[KeyCode::Char('g')]);
    typed(&mut panel, &disk, "nowhere");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(
        matches!(panel.entries, Load::Failed(_)),
        "a path that is not there is told"
    );
}

#[test]
fn the_tilde_goes_home_and_a_tilde_in_a_path_is_the_home_folder() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[KeyCode::Char('~')]);
    assert_eq!(panel.folder, crate::model::start_folder());
    let mut other = panel_on(&disk, "/home");
    press(&mut other, &disk, &[KeyCode::Char('g')]);
    typed(&mut other, &disk, "~/x");
    press(&mut other, &disk, &[KeyCode::Enter]);
    assert_eq!(other.folder, crate::model::start_folder().join("x"));
    pump(&mut other, &disk);
}

#[test]
fn r_reads_the_folder_again_keeping_the_cursor() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[KeyCode::Char('j')]);
    let before = disk.log().iter().filter(|l| *l == "list /home").count();
    press(&mut panel, &disk, &[KeyCode::Char('r')]);
    assert_eq!(
        disk.log().iter().filter(|l| *l == "list /home").count(),
        before + 1
    );
    assert_eq!(under(&panel), "bob");
}

#[test]
fn the_dots_in_a_path_are_worked_out_as_words_and_the_root_has_nothing_above() {
    use std::path::Path;

    use super::keys::lexical;
    for (path, expected) in [
        ("/a/b/../c", "/a/c"),
        ("/a/./b", "/a/b"),
        ("/..", "/"),
        ("/../../a", "/a"),
        ("/a/b/..", "/a"),
        ("/a/..", "/"),
        ("/", "/"),
    ] {
        assert_eq!(lexical(Path::new(path)), PathBuf::from(expected), "{path}");
    }
}
