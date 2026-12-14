use super::*;

fn screen(rows: u16, cols: u16, input: &[u8]) -> Screen {
    let mut screen = Screen::new(Size::clamped(rows, cols));
    screen.feed(input);
    screen
}

fn typed(screen: &mut Screen, query: &str) -> Search {
    let mut search = Search::default();
    for c in query.chars() {
        search.push(c, screen);
    }
    search
}

fn at(line: usize, col: u16, width: u16) -> Found {
    Found { line, col, width }
}

#[test]
fn matches_are_found_in_reading_order_on_the_screen_and_in_the_history() {
    let mut s = screen(3, 20, b"one cat\r\ntwo\r\nthree cat cat\r\nfour\r\nfive");
    let search = typed(&mut s, "cat");
    assert_eq!(search.found, [at(0, 4, 3), at(2, 6, 3), at(2, 10, 3)]);
    assert_eq!(search.count(), 3);
}

#[test]
fn small_letters_match_capitals_but_a_capital_in_the_query_must_match() {
    let mut s = screen(2, 20, b"Hello hello");
    assert_eq!(typed(&mut s, "hello").count(), 2);
    assert_eq!(typed(&mut s, "Hello").found, [at(0, 0, 5)]);
}

#[test]
fn a_wide_character_takes_two_cells() {
    let mut s = screen(1, 10, "a世b".as_bytes());
    assert_eq!(typed(&mut s, "世b").found, [at(0, 1, 3)]);
}

#[test]
fn the_newest_match_is_the_first_shown_and_the_others_are_one_step_away_and_round() {
    let mut s = screen(2, 10, b"x1\r\nx2\r\nx3\r\nx4\r\nx5");
    let mut search = typed(&mut s, "x");
    assert_eq!(search.position(), Some(5));
    search.older(&mut s);
    assert_eq!(search.position(), Some(4));
    for _ in 0..4 {
        search.older(&mut s);
    }
    assert_eq!(search.position(), Some(5), "round to the newest");
    search.newer(&mut s);
    assert_eq!(search.position(), Some(1), "round to the oldest");
}

#[test]
fn going_to_a_match_scrolls_the_history_to_it_and_leaves_the_view_alone_otherwise() {
    let mut s = screen(4, 10, b"needle\r\na\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng");
    assert_eq!(s.offset(), 0);
    let search = typed(&mut s, "needle");
    assert!(s.offset() > 0);
    assert!(s.top_line() <= search.found[0].line);
    // Finding what is not there does not move it.
    let before = s.offset();
    let _ = typed(&mut s, "nothing like it");
    assert_eq!(s.offset(), before);
}

#[test]
fn looking_for_nothing_finds_nothing() {
    let mut s = screen(2, 10, b"abc");
    let mut search = typed(&mut s, "");
    assert_eq!(search.count(), 0);
    assert_eq!(search.position(), None);
    search.older(&mut s);
    search.newer(&mut s);
    assert_eq!(search.position(), None);
}

#[test]
fn the_query_is_bounded_and_has_no_control_characters() {
    let mut s = screen(2, 10, b"abc");
    let mut search = typed(&mut s, &"a".repeat(LONGEST_QUERY + 20));
    assert_eq!(search.query().chars().count(), LONGEST_QUERY);
    search.push('\x1b', &mut s);
    search.push('\n', &mut s);
    assert_eq!(search.query().chars().count(), LONGEST_QUERY);
    search.pop(&mut s);
    assert_eq!(search.query().chars().count(), LONGEST_QUERY - 1);
}

#[test]
fn the_matches_kept_are_bounded() {
    let mut s = screen(200, 100, "a".repeat(100 * 400).as_bytes());
    assert_eq!(typed(&mut s, "a").count(), MOST_MATCHES);
}

#[test]
fn a_program_that_prints_makes_the_matches_be_looked_for_again() {
    let mut s = screen(2, 10, b"cat");
    let mut search = typed(&mut s, "cat");
    s.feed(b"\r\ncat\r\ncat");
    assert_eq!(search.count(), 1, "not until it is asked");
    search.mark_stale();
    search.refresh(&mut s);
    assert_eq!(search.count(), 3);
}

#[test]
fn the_matches_are_marked_and_the_one_shown_has_the_accent() {
    let mut s = screen(2, 10, b"cat dog\r\ncat");
    let mut search = typed(&mut s, "cat");
    let area = Rect::new(1, 1, 10, 2);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 12, 4));
    search.paint(&mut buffer, area, s.size(), s.top_line());
    // The newest is the one shown.
    assert_eq!(buffer[(1, 2)].bg, palette::accent());
    assert_eq!(buffer[(3, 2)].bg, palette::accent());
    assert_eq!(buffer[(1, 1)].bg, palette::warn());
    assert_ne!(buffer[(4, 1)].bg, palette::warn(), "between the words");
    search.older(&mut s);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 12, 4));
    search.paint(&mut buffer, area, s.size(), s.top_line());
    assert_eq!(buffer[(1, 1)].bg, palette::accent());
}

#[test]
fn what_is_not_in_the_area_is_not_marked() {
    let mut s = screen(3, 10, b"cat\r\ncat\r\ncat");
    let search = typed(&mut s, "cat");
    let area = Rect::new(0, 0, 2, 1);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 10, 3));
    search.paint(&mut buffer, area, s.size(), 0);
    assert_eq!(buffer[(1, 0)].bg, palette::warn());
    assert_ne!(buffer[(2, 0)].bg, palette::warn());
    assert_ne!(buffer[(0, 1)].bg, palette::warn());
}
