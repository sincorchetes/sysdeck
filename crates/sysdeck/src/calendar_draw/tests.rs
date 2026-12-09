use jiff::civil::date;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};

use super::*;

fn open() -> Calendar {
    let mut calendar = Calendar::default();
    calendar.open(date(2026, 12, 9));
    calendar
}

fn render(calendar: &Calendar, width: u16, height: u16) -> (Buffer, Option<Rect>) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let mut rect = None;
    click::clear();
    terminal.draw(|f| rect = draw(f, calendar)).unwrap();
    (terminal.backend().buffer().clone(), rect)
}

fn text(buffer: &Buffer) -> String {
    let area = buffer.area;
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn nothing_is_drawn_while_it_is_closed() {
    let (buffer, rect) = render(&Calendar::default(), 80, 24);

    assert_eq!(rect, None);
    assert!(text(&buffer).trim().is_empty());
}

#[test]
fn it_sits_in_the_corner_above_the_last_row_and_shows_the_month() {
    let (buffer, rect) = render(&open(), 80, 24);
    let rect = rect.unwrap();
    let screen = text(&buffer);

    assert_eq!(rect, Rect::new(52, 11, WIDTH, HEIGHT));
    for part in [
        "December 2026",
        "Mo Tu We Th Fr Sa Su",
        " 49 ",
        "31",
        "t: today",
    ] {
        assert!(screen.contains(part), "{part}");
    }
}

#[test]
fn today_is_marked_in_the_accent_color_and_no_other_day_is() {
    let (buffer, _) = render(&open(), 80, 24);
    let screen = text(&buffer);
    let find = |needle: &str| {
        let (y, row) = screen
            .lines()
            .enumerate()
            .find(|(_, row)| row.contains(needle))
            .unwrap();
        let byte = row.find(needle).unwrap();
        (
            u16::try_from(row[..byte].chars().count()).unwrap(),
            u16::try_from(y).unwrap(),
        )
    };
    // The week of the 9th: " 50  7  8  9 ..." (Monday the 7th).
    let (x, y) = find(" 9 ");

    assert!(buffer[(x + 1, y)].modifier.contains(Modifier::REVERSED));
    assert!(!buffer[(x - 3, y)].modifier.contains(Modifier::REVERSED));
}

#[test]
fn the_arrows_and_the_keys_can_be_clicked() {
    let (_, rect) = render(&open(), 80, 24);
    let rect = rect.unwrap();

    let regions = click::take();
    let keys: Vec<KeyCode> = regions.iter().flat_map(|r| r.keys.clone()).collect();

    assert_eq!(
        keys,
        [
            KeyCode::Up,
            KeyCode::Left,
            KeyCode::Right,
            KeyCode::Down,
            KeyCode::Char('t'),
            KeyCode::Esc
        ]
    );
    // The arrows are on the first line inside the box, at its two sides.
    assert!(regions[..4].iter().all(|r| r.area.y == rect.y + 1));
    assert!(regions[0].area.x < regions[1].area.x && regions[2].area.x < regions[3].area.x);
}

#[test]
fn it_fits_a_small_screen() {
    let (_, rect) = render(&open(), 20, 8);

    assert!(rect.unwrap().height <= 7);
}
