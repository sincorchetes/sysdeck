//! What is shown: which pixels of which picture land where, what is let go and answered.

use std::time::Duration;

use super::client::{Client, connected, pattern};
use crate::damage::Rect;

fn pixel(client: &super::client::Client, x: usize, y: usize) -> Vec<u8> {
    let shown = client.served.shown.lock().unwrap();
    let at = y * shown.stride + x * 4;
    shown.picture[at..at + 4].to_vec()
}

fn at(x: u32, y: u32, w: u32, h: u32) -> Rect {
    Rect { x, y, w, h }
}

#[test]
fn only_what_is_damaged_is_copied_and_where_the_buffer_says() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    // 10 by 4 pixels in rows of 48 bytes, from byte 16 of the pool.
    let buffer = client.buffer(&pattern(16, 10, 4, 48), 4096, (16, 10, 4, 48));
    window.surface.attach(Some(&buffer), 0, 0);
    window.surface.damage_buffer(2, 1, 3, 2);
    window.surface.commit();
    client.roundtrip().unwrap();
    assert_eq!(
        client.served.shown.lock().unwrap().damage,
        [vec![at(2, 1, 3, 2)]]
    );
    for (x, y) in [(2, 1), (4, 1), (2, 2), (4, 2)] {
        assert_eq!(
            pixel(&client, x, y),
            [u8::try_from(x).unwrap(), u8::try_from(y).unwrap(), 7, 0],
            "{x},{y}"
        );
    }
    // Next to it, in the buffer and not damaged: not copied.
    for (x, y) in [(1, 1), (5, 1), (2, 0), (2, 3), (0, 0)] {
        assert_eq!(pixel(&client, x, y), [0, 0, 0, 0], "{x},{y}");
    }
}

#[test]
fn rows_that_start_at_the_edge_but_do_not_reach_the_other_are_read_one_by_one() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    let buffer = client.buffer(&pattern(0, 10, 4, 48), 4096, (0, 10, 4, 48));
    window.surface.attach(Some(&buffer), 0, 0);
    window.surface.damage_buffer(0, 1, 3, 2);
    window.surface.commit();
    client.roundtrip().unwrap();
    for (x, y) in [(0, 1), (2, 1), (0, 2), (2, 2)] {
        assert_eq!(
            pixel(&client, x, y),
            [u8::try_from(x).unwrap(), u8::try_from(y).unwrap(), 7, 0],
            "{x},{y}"
        );
    }
    assert_eq!(pixel(&client, 3, 1), [0, 0, 0, 0]);
    assert_eq!(pixel(&client, 0, 0), [0, 0, 0, 0]);
}

#[test]
fn whole_rows_that_follow_each_other_are_read_at_once_and_land_in_their_rows() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    let buffer = client.buffer(&pattern(0, 10, 4, 40), 4096, (0, 10, 4, 40));
    window.surface.attach(Some(&buffer), 0, 0);
    window.surface.damage_buffer(0, 1, 10, 2);
    window.surface.commit();
    client.roundtrip().unwrap();
    for (x, y) in [(0, 1), (9, 1), (0, 2), (9, 2), (4, 2)] {
        assert_eq!(
            pixel(&client, x, y),
            [u8::try_from(x).unwrap(), u8::try_from(y).unwrap(), 7, 0],
            "{x},{y}"
        );
    }
    for (x, y) in [(0, 0), (9, 0), (0, 3), (9, 3)] {
        assert_eq!(pixel(&client, x, y), [0, 0, 0, 0], "{x},{y}");
    }
}

#[test]
fn damage_past_the_buffer_is_cut_and_no_damage_is_all_of_the_buffer() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    let buffer = client.buffer(&pattern(0, 10, 4, 40), 4096, (0, 10, 4, 40));
    window.surface.attach(Some(&buffer), 0, 0);
    window.surface.damage_buffer(8, 2, 100, 100);
    window.surface.commit();
    client.roundtrip().unwrap();
    window.surface.attach(Some(&buffer), 0, 0);
    window.surface.commit();
    client.roundtrip().unwrap();
    assert_eq!(
        client.served.shown.lock().unwrap().damage,
        [vec![at(8, 2, 2, 2)], vec![at(0, 0, 10, 4)]]
    );
    assert_eq!(pixel(&client, 9, 3), [9, 3, 7, 0]);
    assert_eq!(pixel(&client, 0, 0), [0, 0, 7, 0], "all of the buffer");
}

#[test]
fn damage_that_is_not_a_rectangle_is_not_taken_and_too_much_of_it_is_all_of_the_picture() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    let buffer = client.buffer(&pattern(0, 10, 4, 40), 4096, (0, 10, 4, 40));
    window.surface.attach(Some(&buffer), 0, 0);
    // Nothing wide, nothing high, a negative size, and a corner that is left of the picture.
    window.surface.damage_buffer(0, 0, 0, 4);
    window.surface.damage_buffer(0, 0, 10, 0);
    window.surface.damage_buffer(0, 0, -3, 4);
    window.surface.damage_buffer(-2, -2, 4, 4);
    window.surface.commit();
    client.roundtrip().unwrap();
    // Only the last one counts, with the part that is left of the picture put at its edge.
    assert_eq!(
        client.served.shown.lock().unwrap().damage,
        [vec![at(0, 0, 4, 4)]]
    );
    window.surface.attach(Some(&buffer), 0, 0);
    for _ in 0..100 {
        window.surface.damage_buffer(1, 1, 1, 1);
    }
    window.surface.commit();
    client.roundtrip().unwrap();
    assert_eq!(
        client.served.shown.lock().unwrap().damage[1],
        [at(0, 0, 10, 4)]
    );
}

#[test]
fn a_picture_bigger_than_the_output_is_cut_to_it() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    let buffer = client.buffer(&vec![9; 900 * 500 * 4], 900 * 500 * 4, (0, 900, 500, 3600));
    client.show(&window, &buffer, (900, 500));
    assert_eq!(
        client.served.shown.lock().unwrap().damage,
        [vec![at(0, 0, 800, 400)]]
    );
    assert_eq!(pixel(&client, 799, 399), [9, 9, 9, 9]);
}

#[test]
fn a_buffer_is_let_go_once_it_is_shown_and_a_frame_is_answered() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    let buffer = client.buffer(&pattern(0, 10, 4, 40), 4096, (0, 10, 4, 40));
    window.surface.attach(Some(&buffer), 0, 0);
    window.surface.damage_buffer(0, 0, 10, 4);
    window.surface.frame(&client.qh(), ());
    window.surface.commit();
    client.roundtrip().unwrap();
    assert_eq!((client.raw.released, client.raw.frames.len()), (1, 1));
}

#[test]
fn the_time_of_a_frame_is_the_time_that_has_passed_in_milliseconds() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    for _ in 0..2 {
        window.surface.frame(&client.qh(), ());
        window.surface.commit();
        client.roundtrip().unwrap();
        std::thread::sleep(Duration::from_millis(40));
    }
    let [first, second] = client.raw.frames[..] else {
        panic!("two frames: {:?}", client.raw.frames);
    };
    assert!(second > first && second - first >= 35, "{first} {second}");
    assert!(second - first < 2000, "{first} {second}");
}

#[test]
fn a_surface_that_is_not_the_window_is_not_shown_and_its_buffer_and_frames_are_let_go() {
    let mut client = connected();
    let surface = client.compositor.create_surface(&client.qh(), ());
    let buffer = client.buffer(&pattern(0, 4, 4, 16), 4096, (0, 4, 4, 16));
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, 4, 4);
    surface.frame(&client.qh(), ());
    surface.commit();
    client.roundtrip().unwrap();
    assert_eq!((client.raw.released, client.raw.frames.len()), (1, 1));
    assert_eq!(client.served.pictures(), 0);
}

#[test]
fn a_buffer_that_is_taken_off_makes_the_screen_black_all_of_it() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    let buffer = client.buffer(&vec![9; 900 * 500 * 4], 900 * 500 * 4, (0, 900, 500, 3600));
    client.show(&window, &buffer, (900, 500));
    window.surface.attach(None, 0, 0);
    window.surface.commit();
    client.roundtrip().unwrap();
    let shown = client.served.shown.lock().unwrap();
    assert_eq!(shown.damage[1], [at(0, 0, 800, 400)]);
    assert!(shown.picture.iter().all(|byte| *byte == 0));
}

#[test]
fn a_window_that_is_gone_leaves_room_for_another() {
    // By its toplevel.
    let mut client = connected();
    let window = client.window();
    window.toplevel.destroy();
    client.roundtrip().unwrap();
    let qh = client.qh();
    let surface = client.compositor.create_surface(&qh, ());
    let shell = client.base.get_xdg_surface(&surface, &qh, ());
    let _toplevel = shell.get_toplevel(&qh, ());
    client.roundtrip().unwrap();
    // And by its surface.
    let mut client = connected();
    let window = client.window();
    window.toplevel.destroy();
    window.shell.destroy();
    window.surface.destroy();
    client.roundtrip().unwrap();
    let _again = client.window();
}

#[test]
fn as_many_frames_as_may_wait_are_answered_at_the_commit_and_one_more_ends_the_client() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    for _ in 0..64 {
        window.surface.frame(&client.qh(), ());
    }
    client.roundtrip().unwrap();
    assert!(client.raw.frames.is_empty(), "they wait for the commit");
    window.surface.commit();
    client.roundtrip().unwrap();
    assert_eq!(client.raw.frames.len(), 64);
    // One more than may wait: not answered at once (the library cannot stand it), and no more.
    for _ in 0..65 {
        window.surface.frame(&client.qh(), ());
    }
    let error = client.refused();
    assert_eq!(
        (error.object_interface.as_str(), error.code),
        ("wl_surface", 255)
    );
    assert!(Client::says(&error, "frames"), "{}", error.message);
}

#[test]
fn a_surface_that_goes_takes_the_window_with_it_only_if_it_was_the_window() {
    // The window's own surface, destroyed with nothing else: there is no window.
    let mut client = connected();
    let window = client.window();
    window.surface.destroy();
    client.roundtrip().unwrap();
    let _again = client.window();
    // Another surface that goes: the window stays, and a second one is still refused.
    let mut client = connected();
    let _window = client.window();
    let other = client.compositor.create_surface(&client.qh(), ());
    other.destroy();
    client.roundtrip().unwrap();
    let qh = client.qh();
    let surface = client.compositor.create_surface(&qh, ());
    let shell = client.base.get_xdg_surface(&surface, &qh, ());
    let _second = shell.get_toplevel(&qh, ());
    assert!(client.roundtrip().is_err());
}
