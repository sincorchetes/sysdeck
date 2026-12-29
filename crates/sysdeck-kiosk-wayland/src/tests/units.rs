//! The small pieces that need no client.

use std::os::unix::net::UnixStream;

use crate::{Kiosk, Mode, Presenter, Refused, damage::Rect, picture_bytes};

struct Nothing;

impl Presenter for Nothing {
    fn present(&mut self, _: &[u8], _: usize, _: &[Rect]) -> std::io::Result<()> {
        Ok(())
    }
}

fn mode(width: u32, height: u32) -> Mode {
    Mode {
        width,
        height,
        refresh: 60_000,
    }
}

#[test]
fn a_picture_is_four_bytes_a_pixel_and_not_one_with_no_pixel_or_with_too_many() {
    assert_eq!(picture_bytes(mode(800, 400)), Some(800 * 400 * 4));
    assert_eq!(picture_bytes(mode(1, 1)), Some(4));
    assert_eq!(
        picture_bytes(mode(16_384, 16_384)),
        Some(16_384 * 16_384 * 4)
    );
    assert_eq!(picture_bytes(mode(0, 400)), None);
    assert_eq!(picture_bytes(mode(800, 0)), None);
    assert_eq!(picture_bytes(mode(16_385, 400)), None);
    assert_eq!(picture_bytes(mode(800, 16_385)), None);
}

#[test]
fn what_cannot_be_made_is_said() {
    let keymap = super::harness::KEYMAP;
    let refused = |mode, keymap: &str| Kiosk::new(mode, keymap, Box::new(Nothing)).err().unwrap();
    assert!(matches!(refused(mode(0, 0), keymap), Refused::Size));
    assert!(matches!(
        refused(mode(800, 400), "not a keymap"),
        Refused::Keymap
    ));
    assert!(matches!(
        refused(mode(800, 400), &"x".repeat(1 << 20)),
        Refused::Keymap
    ));
    for (error, words) in [
        (Refused::Size, "size"),
        (Refused::Keymap, "keymap"),
        (Refused::Io(std::io::Error::other("no memory")), "no memory"),
    ] {
        assert!(error.to_string().contains(words), "{error}");
    }
}

#[test]
fn there_is_one_client_and_the_server_has_not_ended_until_it_is_gone() {
    let mut kiosk = Kiosk::new(
        super::harness::MODE,
        super::harness::KEYMAP,
        Box::new(Nothing),
    )
    .unwrap();
    assert!(!kiosk.ended(), "no client yet is not a client that left");
    let (first, theirs) = UnixStream::pair().unwrap();
    kiosk.connect(theirs).unwrap();
    let (_second, theirs) = UnixStream::pair().unwrap();
    assert!(kiosk.connect(theirs).is_err());
    assert!(kiosk.dispatch().unwrap());
    drop(first);
    // The server learns that the client is gone when it reads.
    for _ in 0..50 {
        if !kiosk.dispatch().unwrap() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(kiosk.ended());
    assert_eq!(kiosk.failure(), None);
}

#[test]
fn rows_are_read_at_once_only_when_they_start_at_the_edge_and_have_no_padding() {
    let rect = |x, w| Rect { x, y: 3, w, h: 2 };
    assert!(crate::shm::one_read(rect(0, 10), 40));
    assert!(!crate::shm::one_read(rect(0, 3), 40), "part of the row");
    assert!(!crate::shm::one_read(rect(1, 10), 40), "not at the edge");
    assert!(
        !crate::shm::one_read(rect(0, 10), 48),
        "padding after each row"
    );
    assert!(
        !crate::shm::one_read(rect(0, 10), 36),
        "a row of the buffer is shorter"
    );
}

#[test]
fn a_serial_was_never_sent_when_it_is_ahead_of_the_last_by_less_than_half_the_range() {
    use crate::xdg::never_sent;
    assert!(!never_sent(7, 7), "the last one is the one that was sent");
    assert!(never_sent(7, 8));
    assert!(never_sent(7, 7 + (u32::MAX / 2 - 1)));
    assert!(
        !never_sent(7, 7 + u32::MAX / 2),
        "from half the range on it is behind"
    );
    assert!(!never_sent(7, 6), "an old one is not wrong");
    assert!(!never_sent(7, 0));
    // The serials go round.
    assert!(never_sent(u32::MAX, 0));
    assert!(never_sent(u32::MAX - 1, 1));
    assert!(!never_sent(0, u32::MAX));
}
