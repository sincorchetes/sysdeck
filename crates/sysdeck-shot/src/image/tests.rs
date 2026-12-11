use super::*;

/// Each pixel holds its column and its row.
fn picture(width: u32, height: u32) -> Image {
    let pixels = (0..height)
        .flat_map(|y| (0..width).flat_map(move |x| [x as u8, y as u8, 0, 255]))
        .collect();
    Image {
        width,
        height,
        pixels,
    }
}

fn bytes(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    [&width.to_le_bytes()[..], &height.to_le_bytes(), pixels].concat()
}

#[test]
fn what_the_compositor_writes_is_read_back() {
    let image = picture(3, 2);
    let read = Image::read(&bytes(3, 2, &image.pixels)[..]).unwrap();
    assert_eq!(read, image);
}

#[test]
fn a_size_that_cannot_be_or_a_short_file_is_refused() {
    for (width, height) in [(0, 1), (1, 0), (LARGEST + 1, 1), (1, LARGEST + 1)] {
        assert!(Image::read(&bytes(width, height, &[0; 64])[..]).is_err());
    }
    // Within each side, but more pixels than any screens.
    assert!(Image::read(&bytes(LARGEST, LARGEST, &[0; 64])[..]).is_err());
    assert!(Image::read(&bytes(2, 2, &[0; 15])[..]).is_err());
    assert!(Image::read(&[1, 0][..]).is_err());
}

#[test]
fn the_most_pixels_are_two_screens_of_8k_and_not_one_more() {
    assert_eq!(MOST_PIXELS, 66_355_200);
    assert!(fits(7680, 8640));
    assert!(!fits(7680, 8641));
    assert!(fits(LARGEST, 1) && fits(1, LARGEST));
}

#[test]
fn a_part_is_cut_out_and_no_further_than_the_picture() {
    let image = picture(5, 4);
    let area = |x, y, width, height| Area {
        x,
        y,
        width,
        height,
    };
    let cut = image.cut(area(1, 2, 2, 1)).unwrap();
    assert_eq!((cut.width, cut.height), (2, 1));
    assert_eq!(cut.pixels, [1, 2, 0, 255, 2, 2, 0, 255]);
    let edge = image.cut(area(4, 3, 9, 9)).unwrap();
    assert_eq!((edge.width, edge.height), (1, 1));
    assert_eq!(image.cut(image.whole()), Some(image.clone()));
    for nothing in [
        area(5, 0, 1, 1),
        area(0, 4, 1, 1),
        area(9, 9, 1, 1),
        area(0, 0, 0, 3),
    ] {
        assert_eq!(image.cut(nothing), None, "{nothing:?}");
    }
}

#[test]
fn the_png_holds_the_same_pixels() {
    let image = picture(5, 4);
    let file = image.png().unwrap();
    let decoder = png::Decoder::new(std::io::Cursor::new(file));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (5, 4));
    assert_eq!(pixels, image.pixels);
}
