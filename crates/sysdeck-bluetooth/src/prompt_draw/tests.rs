use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use tokio::sync::oneshot;

use super::*;
use crate::agent::{Answer, Ask, Request};

fn prompt(ask: Ask) -> Prompt {
    let (reply, _answer): (_, oneshot::Receiver<Answer>) = oneshot::channel();
    let request = Request {
        ask,
        reply: Some(reply),
    };
    Prompt::from_request(request, |_| "Speaker".to_owned()).unwrap()
}

fn render(prompt: &Prompt, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|f| {
            for y in 0..height {
                for x in 0..width {
                    f.buffer_mut()[(x, y)].set_symbol("x");
                }
            }
            draw(prompt, f, f.area());
        })
        .unwrap();
    terminal.backend().buffer().clone()
}

fn text(buffer: &Buffer) -> String {
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn find(buffer: &Buffer, needle: &str) -> (u16, u16) {
    for (y, row) in text(buffer).lines().enumerate() {
        if let Some(byte) = row.find(needle) {
            let x = row[..byte].chars().count();
            return (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
        }
    }
    panic!("{needle:?} is not on the screen:\n{}", text(buffer));
}

fn confirm() -> Prompt {
    prompt(Ask::Confirm {
        device: "/d".into(),
        passkey: 42,
    })
}

#[test]
fn the_box_is_titled_with_the_device_and_has_a_border_in_the_accent_color() {
    let buffer = render(&confirm(), 80, 20);
    let (x, y) = find(&buffer, "Pairing with Speaker");
    let (corner_x, corner_y) = (x - 2, y);
    assert_eq!(buffer[(corner_x, corner_y)].symbol(), "\u{250c}");
    assert_eq!(buffer[(corner_x, corner_y)].fg, palette::accent());
}

#[test]
fn it_hides_what_is_under_it_and_leaves_the_rest() {
    let buffer = render(&confirm(), 80, 20);
    let (x, y) = find(&buffer, "Pairing with Speaker");
    // Inside the box the filler is gone; far from it, it is still there.
    assert_ne!(buffer[(x + 3, y + 1)].symbol(), "x");
    assert_eq!(buffer[(0, 0)].symbol(), "x");
    assert_eq!(buffer[(79, 19)].symbol(), "x");
}

#[test]
fn the_box_is_in_the_middle() {
    let buffer = render(&confirm(), 80, 20);
    let (x, _) = find(&buffer, "\u{250c}");
    let (right, _) = find(&buffer, "\u{2510}");
    assert_eq!(x, 80 - right - 1, "the same space on both sides");
    let (_, top) = find(&buffer, "\u{250c}");
    let (_, bottom) = find(&buffer, "\u{2514}");
    let below = 20 - bottom - 1;
    assert!(
        top.abs_diff(below) <= 1,
        "about the same space above ({top}) and below ({below})"
    );
}

#[test]
fn a_number_to_compare_is_shown_with_six_digits_and_the_keys_to_answer() {
    let text = text(&render(&confirm(), 80, 20));
    for part in [
        "Does the device show this number too?",
        "000042",
        "y: yes",
        "n: no",
    ] {
        assert!(text.contains(part), "{part:?}\n{text}");
    }
}

#[test]
fn the_number_stands_out() {
    let buffer = render(&confirm(), 80, 20);
    let (x, y) = find(&buffer, "000042");
    assert_eq!(buffer[(x, y)].fg, palette::accent());
}

#[test]
fn asking_to_authorize_names_the_device() {
    let ask = Ask::Authorize {
        device: "/d".into(),
    };
    let text = text(&render(&prompt(ask), 80, 20));
    assert!(text.contains("Allow Speaker to pair?"), "{text}");
    assert!(text.contains("y: yes"));
}

#[test]
fn what_is_typed_shows_with_a_cursor_for_a_pin_and_for_a_passkey() {
    let mut pin = prompt(Ask::Pin {
        device: "/d".into(),
    });
    for c in "12".chars() {
        pin.handle_key(crossterm::event::KeyCode::Char(c));
    }
    let shown = text(&render(&pin, 80, 20));
    assert!(
        shown.contains("Type the PIN of the device:") && shown.contains("> 12_"),
        "{shown}"
    );
    assert!(shown.contains("Enter: send") && shown.contains("Esc: cancel"));

    let mut passkey = prompt(Ask::Passkey {
        device: "/d".into(),
    });
    passkey.handle_key(crossterm::event::KeyCode::Char('7'));
    let shown = text(&render(&passkey, 80, 20));
    assert!(
        shown.contains("Type the code the device shows:") && shown.contains("> 7_"),
        "{shown}"
    );
}

#[test]
fn a_code_for_the_device_is_shown_with_how_much_of_it_was_typed() {
    let pin = prompt(Ask::ShowPin {
        device: "/d".into(),
        pin: "0000".into(),
    });
    let shown = text(&render(&pin, 80, 20));
    assert!(
        shown.contains("Type this PIN on the device:") && shown.contains("0000"),
        "{shown}"
    );
    assert!(shown.contains("Esc: cancel the pairing"));

    let passkey = prompt(Ask::ShowPasskey {
        device: "/d".into(),
        passkey: 4821,
        entered: 2,
    });
    let shown = text(&render(&passkey, 80, 20));
    assert!(
        shown.contains("Type this code on the device:") && shown.contains("004821"),
        "{shown}"
    );
    assert!(shown.contains("2 of 6 typed"), "{shown}");
}

#[test]
fn a_box_bigger_than_the_area_takes_the_area_and_never_panics() {
    for (width, height) in [(1, 1), (10, 3), (30, 4), (58, 6), (200, 3)] {
        render(&confirm(), width, height);
        let mut passkey = prompt(Ask::ShowPasskey {
            device: "/d".into(),
            passkey: 1,
            entered: 0,
        });
        passkey.handle_key(crossterm::event::KeyCode::Esc);
        render(&passkey, width, height);
    }
}

#[test]
fn centering_leaves_the_same_room_on_each_side_and_clips_to_the_area() {
    let area = Rect::new(2, 3, 40, 20);
    let rect = centered(area, 10, 6);
    assert_eq!(rect, Rect::new(17, 10, 10, 6));
    assert_eq!(centered(area, 100, 100), area);
    assert_eq!(
        centered(Rect::new(0, 0, 11, 5), 10, 4),
        Rect::new(0, 0, 10, 4)
    );
}

#[test]
fn the_keys_that_answer_a_pairing_can_be_clicked() {
    use crossterm::event::KeyCode;

    let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
    sysdeck_panel::click::clear();
    terminal.draw(|f| draw(&confirm(), f, f.area())).unwrap();

    let keys: Vec<Vec<KeyCode>> = sysdeck_panel::click::take()
        .into_iter()
        .map(|r| r.keys)
        .collect();
    assert!(keys.contains(&vec![KeyCode::Char('y')]), "{keys:?}");
    assert!(keys.contains(&vec![KeyCode::Char('n')]), "{keys:?}");
}
