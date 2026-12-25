#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::io::Write;
use std::os::unix::net::UnixStream;

use sysdeck_compositor::reexports::wayland_server::Display;
use sysdeck_compositor::reexports::wayland_server::backend::ClientData;
use sysdeck_pixels::read_picture;

use super::*;

struct Nothing;
impl ClientData for Nothing {}

/// The ids of `count` clients of one display of no use: enough to tell one program from another.
fn clients(count: usize) -> Vec<ClientId> {
    let display = Display::<()>::new().unwrap();
    (0..count)
        .map(|_| {
            let (stream, _other) = UnixStream::pair().unwrap();
            let client = display.handle().insert_client(stream, Arc::new(Nothing));
            client.unwrap().id()
        })
        .collect()
}

fn a_client() -> ClientId {
    clients(1).remove(0)
}

/// Two rows of two pixels: red, green / blue, white.
const RGBA: [u8; 16] = [
    255, 0, 0, 255, 0, 255, 0, 255, //
    0, 0, 255, 255, 255, 255, 255, 255,
];

#[test]
fn the_pixels_of_a_format_with_red_last_keep_their_order() {
    let out = arrange(&RGBA, (2, 2), Fourcc::Abgr8888).unwrap();
    assert_eq!(out, RGBA);
    assert_eq!(arrange(&RGBA, (2, 2), Fourcc::Xbgr8888).unwrap(), RGBA);
}

#[test]
fn the_pixels_of_a_format_with_blue_first_swap_red_and_blue() {
    let out = arrange(&RGBA, (2, 2), Fourcc::Xrgb8888).unwrap();
    assert_eq!(&out[..4], &[0, 0, 255, 255]);
    assert_eq!(&out[4..8], &[0, 255, 0, 255]);
    assert_eq!(arrange(&RGBA, (2, 2), Fourcc::Argb8888).unwrap(), out);
}

#[test]
fn the_rows_keep_their_order_so_the_picture_is_not_turned_over() {
    let out = arrange(&RGBA, (2, 2), Fourcc::Xrgb8888).unwrap();
    // The first row is still the first: red, green, then blue, white; red and blue swapped.
    assert_eq!(&out[..4], &[0, 0, 255, 255]);
    assert_eq!(&out[8..12], &[255, 0, 0, 255]);
}

#[test]
fn a_picture_that_is_not_the_size_said_is_refused() {
    assert!(arrange(&RGBA, (3, 2), Fourcc::Abgr8888).is_err());
    assert!(arrange(&[], (0, 0), Fourcc::Abgr8888).is_err());
}

#[test]
fn what_is_asked_is_kept_bounded_and_given_up() {
    let mut wanted = HashSet::new();
    for buffer in 0..(MOST_WANTED as u32 + 10) {
        apply(&mut wanted, Command::Want(buffer));
    }
    assert_eq!(wanted.len(), MOST_WANTED);
    apply(&mut wanted, Command::Drop(0));
    assert!(!wanted.contains(&0));
    assert_eq!(wanted.len(), MOST_WANTED - 1);
}

fn wait_until(mut done: impl FnMut() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("it did not happen");
}

#[test]
fn a_program_gets_the_pixels_of_the_buffers_it_asked_for_and_only_those() {
    let (ours, mut portal) = UnixStream::pair().unwrap();
    let client = a_client();
    let out = PixelOut::start(ours, client.clone()).unwrap();
    assert!(!out.wants(&client, 9));
    portal.write_all(&Command::Want(9).to_bytes()).unwrap();
    wait_until(|| out.wants(&client, 9));
    assert!(!out.wants(&client, 10));
    let header = Header::new(9, (2, 2), 0x3452_3258).unwrap();
    out.give(header, RGBA.to_vec()).unwrap();
    let (got, pixels) = read_picture(&mut portal).unwrap().unwrap();
    assert_eq!((got, pixels), (header, RGBA.to_vec()));
    portal.write_all(&Command::Drop(9).to_bytes()).unwrap();
    wait_until(|| !out.wants(&client, 9));
}

#[test]
fn another_program_is_given_nothing_even_for_the_same_number() {
    let (ours, mut portal) = UnixStream::pair().unwrap();
    let ids = clients(2);
    let (client, other) = (ids[0].clone(), ids[1].clone());
    let out = PixelOut::start(ours, client.clone()).unwrap();
    portal.write_all(&Command::Want(1).to_bytes()).unwrap();
    wait_until(|| out.wants(&client, 1));
    assert!(!out.wants(&other, 1));
}

#[test]
fn a_channel_that_closed_ends_what_is_wanted_and_refuses_pictures() {
    let (ours, mut portal) = UnixStream::pair().unwrap();
    let client = a_client();
    let out = PixelOut::start(ours, client.clone()).unwrap();
    portal.write_all(&Command::Want(2).to_bytes()).unwrap();
    wait_until(|| out.wants(&client, 2));
    drop(portal);
    wait_until(|| !out.wants(&client, 2));
    let header = Header::new(2, (2, 2), 0x3452_3258).unwrap();
    // The writer finds the channel closed on the first picture and goes: the next are refused.
    let _ = out.give(header, RGBA.to_vec());
    wait_until(|| out.give(header, RGBA.to_vec()).is_err());
}

#[test]
fn a_channel_is_open_until_the_program_closes_it() {
    let (ours, portal) = UnixStream::pair().unwrap();
    let out = PixelOut::start(ours, a_client()).unwrap();
    assert!(out.is_open());
    drop(portal);
    wait_until(|| !out.is_open());
}
