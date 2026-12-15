#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use super::*;

fn picture(format: u32, pixels: Vec<u8>, width: u32, height: u32, stride: u32) -> Picture {
    Picture {
        width,
        height,
        format,
        stride,
        pixels,
    }
}

/// What a PNG of this was written as: its size and its pixels.
fn decoded(file: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(file))
        .read_info()
        .unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    (
        info.width,
        info.height,
        buffer[..info.buffer_size()].to_vec(),
    )
}

#[test]
fn each_format_puts_red_green_and_blue_where_it_keeps_them() {
    // One pixel of 1 x 1 with a row of 8 bytes, the last four of which are not the picture.
    let bytes = vec![10, 20, 30, 0, 9, 9, 9, 9];
    let blue_first = picture(XRGB8888, bytes.clone(), 1, 1, 8);
    assert_eq!(
        decoded(&to_png(&blue_first).unwrap()),
        (1, 1, vec![30, 20, 10, 255])
    );
    let red_first = picture(ABGR8888, bytes, 1, 1, 8);
    assert_eq!(
        decoded(&to_png(&red_first).unwrap()),
        (1, 1, vec![10, 20, 30, 255])
    );
}

#[test]
fn a_picture_that_makes_no_sense_is_an_error_and_never_a_panic() {
    assert!(to_png(&picture(0, vec![0; 4], 1, 1, 4)).is_err());
    assert!(to_png(&picture(XRGB8888, vec![0; 3], 1, 1, 4)).is_err());
    assert!(to_png(&picture(XRGB8888, vec![0; 8], 2, 1, 4)).is_err());
    assert!(to_png(&picture(XRGB8888, vec![0; 8], u32::MAX, u32::MAX, u32::MAX)).is_err());
}

#[test]
fn the_address_names_the_file_with_nothing_that_could_be_read_as_more() {
    let path = PathBuf::from("/home/u/Pictures/Screenshots/screenshot 1#2?.png");
    assert_eq!(
        uri_of(&path),
        "file:///home/u/Pictures/Screenshots/screenshot%201%232%3F.png"
    );
    assert_eq!(uri_of(Path::new("/a-b_c.d~e")), "file:///a-b_c.d~e");
}
