//! What the window does with what the compositor and the program say.

use sysdeck_wayland::testing::output::{Command, Told, XdgAsked};

use super::world::World;

/// The number of `Xrgb8888` in the protocol.
const XRGB8888: u32 = 1;

fn made(log: &[Told]) -> Vec<(i32, i32, i32, u32)> {
    log.iter()
        .filter_map(|told| match told {
            Told::Buffer(made) => Some((made.size.0, made.size.1, made.stride, made.format)),
            _ => None,
        })
        .collect()
}

fn damaged(log: &[Told]) -> Vec<(i32, i32, i32, i32)> {
    log.iter()
        .filter_map(|told| match told {
            Told::Damaged(x, y, width, height) => Some((*x, *y, *width, *height)),
            _ => None,
        })
        .collect()
}

fn attached(log: &[Told]) -> Vec<i32> {
    log.iter()
        .filter_map(|told| match told {
            Told::Attached(at) => Some(*at),
            _ => None,
        })
        .collect()
}

/// A world whose first frame was shown: the window is configured, and the frame is not done yet.
fn shown(size: (u32, u32)) -> World {
    let mut world = World::new();
    world.settle();
    let first = world.commits();
    world.configure(size);
    world.until(|world| world.commits() > first);
    world
}

#[test]
fn the_window_is_asked_for_as_the_login_screen_and_committed_to_be_configured() {
    let mut world = World::new();
    world.settle();
    let asked: Vec<_> = world
        .log
        .iter()
        .filter_map(|told| match told {
            Told::Xdg(asked) => Some(asked),
            _ => None,
        })
        .collect();
    assert_eq!(
        asked,
        [
            &XdgAsked::Made,
            &XdgAsked::Title("sysdeck Login".into()),
            &XdgAsked::AppId("sysdeck-greeter".into()),
            &XdgAsked::Fullscreen(false),
        ]
    );
    assert_eq!(world.commits(), 1);
    assert!(world.started().is_empty(), "the program waits for its size");
}

#[test]
fn the_first_configure_starts_the_program_at_its_size_and_shows_the_whole_picture() {
    let world = shown((800, 400));
    assert_eq!(world.started(), [world.cells_for((800, 400))]);
    let (columns, rows) = world.client.app.soft.fits((800, 400));
    let (screen_rows, screen_columns) = world.client.app.screen.screen().size();
    assert_eq!((screen_rows.get(), screen_columns.get()), (rows, columns));
    assert_eq!(
        made(&world.log),
        [(800, 400, 3200, XRGB8888), (800, 400, 3200, XRGB8888)]
    );
    assert_eq!(damaged(&world.log), [(0, 0, 800, 400)]);
    assert_eq!(attached(&world.log).len(), 1);
    let (seen, picture) = world.last_seen_and_picture();
    assert_eq!(seen, picture, "the buffer is the picture");
    assert!(world.client.app.frame_pending);
}

#[test]
fn a_configure_with_no_size_is_the_size_it_had_or_the_one_that_it_falls_back_to() {
    let world = shown((0, 0));
    assert_eq!(made(&world.log)[0], (1280, 720, 5120, XRGB8888));
    let mut world = shown((640, 480));
    world.configure((0, 0));
    world.settle();
    assert_eq!(
        made(&world.log).len(),
        2,
        "no new buffers: it is the size it had"
    );
}

#[test]
fn what_the_program_writes_is_shown_in_the_frame_after_the_one_that_is_on_the_screen() {
    let mut world = shown((800, 400));
    let mark = world.log.len();
    world
        .program
        .as_ref()
        .unwrap()
        .send(b"hello".to_vec())
        .unwrap();
    world.settle();
    assert_eq!(
        world.commits(),
        2,
        "nothing is shown until the frame is done"
    );
    world.frame_done();
    world.until(|world| world.commits() == 3);
    let height = i32::try_from(world.client.app.soft.cell().height).unwrap();
    assert_eq!(damaged(world.since(mark)), [(0, 0, 800, height)]);
    let ats = attached(&world.log);
    assert_ne!(
        ats[0], ats[1],
        "the other buffer, which the compositor still does not have"
    );
    let (seen, picture) = world.last_seen_and_picture();
    assert_eq!(seen, picture);
}

#[test]
fn what_comes_before_the_frame_is_one_commit() {
    let mut world = shown((800, 400));
    let mark = world.log.len();
    for line in [&b"one\r\n"[..], b"two\r\n", b"three"] {
        world.program.as_ref().unwrap().send(line.to_vec()).unwrap();
    }
    world.settle();
    world.frame_done();
    world.until(|world| world.commits() == 3);
    world.settle();
    assert_eq!(world.commits(), 3);
    let height = i32::try_from(world.client.app.soft.cell().height).unwrap();
    assert_eq!(damaged(world.since(mark)), [(0, 0, 800, 3 * height)]);
}

#[test]
fn a_screen_that_did_not_change_is_not_shown_again() {
    let mut world = shown((800, 400));
    world.frame_done();
    world.settle();
    assert_eq!(world.commits(), 2);
    // The program wrote what was already there.
    world
        .program
        .as_ref()
        .unwrap()
        .send(b"\x1b[0m".to_vec())
        .unwrap();
    world.settle();
    assert_eq!(world.commits(), 2);
}

#[test]
fn with_no_free_buffer_it_waits_and_draws_when_the_compositor_lets_one_go() {
    let mut world = shown((800, 400));
    // The second frame takes the second buffer, and the compositor holds both.
    world
        .program
        .as_ref()
        .unwrap()
        .send(b"two".to_vec())
        .unwrap();
    world.settle();
    world.frame_done();
    world.until(|world| world.commits() == 3);
    world
        .program
        .as_ref()
        .unwrap()
        .send(b"\r\nthree".to_vec())
        .unwrap();
    world.settle();
    world.frame_done();
    world.settle();
    assert_eq!(world.commits(), 2 + 1, "no buffer to draw into");
    assert!(!world.client.app.owed.is_empty());
    world.control.send(Command::Release(0));
    world.until(|world| world.commits() == 4);
    assert!(world.client.app.owed.is_empty());
    let (seen, picture) = world.last_seen_and_picture();
    assert_eq!(
        seen, picture,
        "the buffer that was away is brought up to date"
    );
}

#[test]
fn what_the_program_asks_of_the_terminal_is_answered() {
    let mut world = shown((800, 400));
    world
        .program
        .as_ref()
        .unwrap()
        .send(b"ab\x1b[6n".to_vec())
        .unwrap();
    world.until(|world| !world.written().is_empty());
    assert_eq!(world.written(), b"\x1b[1;3R");
}

#[test]
fn a_new_size_makes_new_buffers_tells_the_program_and_shows_all_of_it() {
    let mut world = shown((800, 400));
    world.frame_done();
    world.settle();
    let mark = world.log.len();
    world.configure((1000, 500));
    world.until(|world| world.commits() == 3);
    assert_eq!(world.resizes(), [world.cells_for((1000, 500))]);
    assert_eq!(made(world.since(mark)).len(), 2);
    assert_eq!(made(world.since(mark))[0], (1000, 500, 4000, XRGB8888));
    assert_eq!(damaged(world.since(mark)), [(0, 0, 1000, 500)]);
    let (seen, picture) = world.last_seen_and_picture();
    assert_eq!(seen, picture);
}

#[test]
fn the_cursor_blinks_only_in_the_window_that_has_the_keyboard() {
    let mut world = shown((800, 400));
    world.client.app.blink();
    assert!(!world.client.app.blink_on);
    world.give_a_keyboard();
    assert!(world.client.app.focused);
    world.client.app.dirty = false;
    world.client.app.blink();
    assert!(world.client.app.dirty);
    world.client.app.dirty = false;
    world.control.send(Command::Keyboard(
        sysdeck_wayland::testing::output::KeyMove::Leave,
    ));
    world.settle();
    world.client.app.dirty = false;
    world.client.app.blink();
    assert!(!world.client.app.dirty);
}

/// The color of the pixel `(x, y)` of the picture that the window keeps, red first.
fn pixel(world: &World, x: usize, y: usize) -> [u8; 3] {
    let width = world.client.app.surface.unwrap().0 as usize;
    let at = (y * width + x) * 4;
    let [blue, green, red, _] = world.client.app.frames.shadow()[at..at + 4] else {
        unreachable!()
    };
    [red, green, blue]
}

#[test]
fn the_cursor_is_shown_in_a_window_that_has_no_keyboard_and_blinks_in_the_one_that_has() {
    // The test tells the two apart only if the colors are not the same.
    assert_ne!(sysdeck_grid::FOREGROUND, sysdeck_grid::BACKGROUND);
    let mut world = shown((800, 400));
    // The bottom line of the cell where the cursor is.
    let low = world.client.app.soft.cell().height as usize - 1;
    assert_eq!(pixel(&world, 0, low), sysdeck_grid::FOREGROUND);
    world.give_a_keyboard();
    world.client.app.frame_pending = false;
    world.client.app.blink_on = false;
    world.client.app.dirty = true;
    world.client.app.draw_if_dirty();
    assert_eq!(
        pixel(&world, 0, low),
        sysdeck_grid::BACKGROUND,
        "blinked off"
    );
    world.client.app.frame_pending = false;
    world.client.app.blink_on = true;
    world.client.app.dirty = true;
    world.client.app.draw_if_dirty();
    assert_eq!(
        pixel(&world, 0, low),
        sysdeck_grid::FOREGROUND,
        "blinked on"
    );
}
