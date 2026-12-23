#![allow(clippy::unwrap_used)]

use ratatui::{Terminal, backend::TestBackend};

use super::*;

const NOW: u64 = 2_000_000_000;

fn finder() -> Finder {
    let mut finder = Finder::new();
    finder.waiting.take();
    finder.index = IndexState::Ready(Summary {
        entries: 1234,
        scanned_at: NOW - 300,
        partial: false,
        skipped: 0,
    });
    finder
}

fn row(path: &str, kind: Kind) -> Row {
    Row {
        path: path.to_owned(),
        kind,
    }
}

fn screen(finder: &mut Finder, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| draw(frame, frame.area(), finder, NOW))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect()
}

#[test]
fn the_line_the_state_of_the_index_and_the_hint_are_shown_when_nothing_is_typed() {
    let rows = screen(&mut finder(), 80, 8);
    assert_eq!(rows[0], ">");
    assert_eq!(rows[1], "1234 names, made 5 min ago");
    assert_eq!(rows[2], "");
    assert!(rows[3].starts_with("Type part of a name"), "{rows:?}");
}

#[test]
fn what_is_typed_is_shown_after_the_prompt() {
    let mut finder = finder();
    finder.query = "report pdf".into();
    let rows = screen(&mut finder, 80, 8);
    assert_eq!(rows[0], "> report pdf");
    assert_eq!(rows[3], "Nothing found");
}

#[test]
fn each_state_of_the_index_says_what_is_to_be_done() {
    let cases = [
        (IndexState::Loading, "Reading the index"),
        (IndexState::NoHome, "There is no home"),
        (IndexState::Missing, "There is no index yet. Press Ctrl-R"),
        (
            IndexState::Unreadable("bad magic".into()),
            "The index could not be read: bad magic",
        ),
    ];
    for (state, text) in cases {
        let mut finder = finder();
        finder.index = state;
        let rows = screen(&mut finder, 120, 8);
        assert!(rows[3].starts_with(text), "{text}: {rows:?}");
        assert_eq!(
            rows[1], "",
            "the line of the state says nothing when there is no index"
        );
    }
}

#[test]
fn how_old_the_index_is_goes_in_the_unit_that_says_it_best() {
    let at = |scanned_at: u64| {
        let mut finder = finder();
        finder.index = IndexState::Ready(Summary {
            entries: 7,
            scanned_at,
            partial: false,
            skipped: 0,
        });
        screen(&mut finder, 80, 5)[1].clone()
    };
    assert_eq!(at(NOW), "7 names, made just now");
    assert_eq!(at(NOW - 120), "7 names, made 2 min ago");
    assert_eq!(at(NOW - 7_200), "7 names, made 2 h ago");
    assert_eq!(at(NOW - 3 * 86_400), "7 names, made 3 d ago");
}

#[test]
fn what_is_not_whole_about_the_index_is_said() {
    let mut finder = finder();
    finder.index = IndexState::Ready(Summary {
        entries: 5,
        scanned_at: NOW,
        partial: true,
        skipped: 3,
    });
    finder.scanning = true;
    let line = screen(&mut finder, 120, 5)[1].clone();
    assert_eq!(
        line,
        "5 names, made just now  ·  cut short by a bound  ·  3 could not be taken  ·  scanning..."
    );
}

#[test]
fn a_notice_takes_the_place_of_the_state_and_each_has_its_own_words() {
    let cases = [
        (Notice::Copied("/home/u/a".into()), "Copied: /home/u/a"),
        (Notice::Gone, "It is no longer there"),
        (Notice::Changed, "It is no longer what the index said"),
        (Notice::ScanStarted, "The scan was started"),
        (
            Notice::ScanFailed("no manager".into()),
            "The scan could not be started: no manager",
        ),
        (Notice::IndexUpdated, "The index was made again"),
    ];
    for (notice, text) in cases {
        let mut finder = finder();
        finder.notice = Some(notice);
        let line = screen(&mut finder, 100, 5)[1].clone();
        assert!(line.starts_with(text), "{text}: {line}");
    }
}

#[test]
fn a_question_that_cannot_be_asked_says_why_in_place_of_the_state() {
    let mut finder = finder();
    finder.query_error = Some(QueryError::TooManyWords);
    assert_eq!(screen(&mut finder, 80, 5)[1], "Too many words (at most 8)");
    finder.query_error = Some(QueryError::TooLong);
    assert_eq!(
        screen(&mut finder, 80, 5)[1],
        "The question is too long (at most 256 bytes)"
    );
    finder.query_error = Some(QueryError::Empty);
    assert_eq!(screen(&mut finder, 80, 5)[1], "");
}

#[test]
fn a_notice_goes_before_the_error_of_the_question() {
    let mut finder = finder();
    finder.query_error = Some(QueryError::TooManyWords);
    finder.notice = Some(Notice::Gone);
    assert!(screen(&mut finder, 80, 5)[1].starts_with("It is no longer there"));
}

#[test]
fn each_result_is_its_name_and_the_folder_it_is_in_and_a_folder_ends_in_a_slash() {
    let mut finder = finder();
    finder.query = "r".into();
    finder.rows = vec![
        row("docs/report.txt", Kind::File),
        row("docs/reports", Kind::Directory),
        row("top", Kind::File),
        row("a/b/link", Kind::Other),
    ];
    let rows = screen(&mut finder, 80, 8);
    assert_eq!(rows[3], "  report.txt  docs/");
    assert_eq!(rows[4], "  reports/  docs/");
    assert_eq!(rows[5], "  top");
    assert_eq!(rows[6], "  link  a/b/");
}

#[test]
fn the_selected_result_is_the_one_with_another_background() {
    let mut finder = finder();
    finder.query = "x".into();
    finder.rows = vec![
        row("a", Kind::File),
        row("b", Kind::File),
        row("c", Kind::File),
    ];
    finder.selected = 1;
    let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
    terminal
        .draw(|frame| draw(frame, frame.area(), &mut finder, NOW))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    let background = |y: u16| buffer[(1, y)].bg;
    assert_eq!(background(4), palette::surface());
    assert_ne!(background(3), palette::surface());
    assert_ne!(background(5), palette::surface());
}

#[test]
fn a_name_cannot_write_to_the_terminal() {
    let mut finder = finder();
    finder.query = "x".into();
    finder.rows = vec![row("dir\u{1b}[31m/na\nme\u{7}", Kind::File)];
    let rows = screen(&mut finder, 60, 6);
    assert_eq!(rows[3], "  na?me?  dir?[31m/");
    assert_eq!(clean("a\tb\u{0}c"), "a?b?c");
    assert_eq!(clean("plain ñ 日本"), "plain ñ 日本");
}

#[test]
fn the_selected_row_is_kept_on_the_screen_with_the_least_movement() {
    assert_eq!(window(0, 0, 5), 0);
    assert_eq!(window(4, 0, 5), 0);
    assert_eq!(window(5, 0, 5), 1);
    assert_eq!(window(9, 0, 5), 5);
    assert_eq!(window(7, 5, 5), 5);
    assert_eq!(window(3, 5, 5), 3);
    assert_eq!(window(5, 5, 5), 5);
    assert_eq!(window(9, 5, 5), 5);
    assert_eq!(window(10, 5, 5), 6);
    assert_eq!(window(3, 0, 0), 3);
}

#[test]
fn a_long_list_scrolls_to_the_selected_result() {
    let mut finder = finder();
    finder.query = "x".into();
    finder.rows = (0..30)
        .map(|n| row(&format!("f{n:02}"), Kind::File))
        .collect();
    finder.selected = 25;
    let rows = screen(&mut finder, 40, 8);
    assert_eq!(finder.offset, 21);
    assert_eq!(rows[3], "  f21");
    assert_eq!(rows[7], "  f25");
    finder.selected = 2;
    let rows = screen(&mut finder, 40, 8);
    assert_eq!(finder.offset, 2);
    assert_eq!(rows[3], "  f02");
}

#[test]
fn a_small_screen_is_drawn_without_trouble() {
    for height in 0..=4 {
        let mut finder = finder();
        finder.query = "x".into();
        finder.rows = vec![row("a/b", Kind::File), row("c", Kind::Directory)];
        let rows = screen(&mut finder, 20, height);
        assert_eq!(rows.len(), usize::from(height));
    }
}

#[test]
fn a_question_that_cannot_be_asked_leaves_the_place_of_the_results_empty_and_not_saying_nothing_was_found()
 {
    let mut finder = finder();
    finder.query = "a b c d e f g h i".into();
    finder.query_error = Some(QueryError::TooManyWords);
    let rows = screen(&mut finder, 80, 8);
    assert_eq!(rows[3], "");
    finder.query_error = None;
    assert_eq!(screen(&mut finder, 80, 8)[3], "Nothing found");
}
