use super::*;

fn picture(width: u32, height: u32, stride: u32, pixels: Vec<u8>) -> Picture {
    Picture {
        width,
        height,
        format: XRGB8888,
        stride,
        pixels,
    }
}

#[test]
fn the_names_are_the_bytes_the_other_way_around() {
    assert_eq!(pixel_format(XRGB8888), Some("bgr0"));
    assert_eq!(pixel_format(ARGB8888), Some("bgra"));
    assert_eq!(pixel_format(XBGR8888), Some("rgb0"));
    assert_eq!(pixel_format(ABGR8888), Some("rgba"));
    assert_eq!(pixel_format(0x1234), None);
}

#[test]
fn rows_with_no_padding_are_kept_whole() {
    let pixels: Vec<u8> = (0..16).collect();
    let mut out = vec![99];
    pack(&picture(2, 2, 8, pixels.clone()), None, &mut out).unwrap();
    assert_eq!(out, pixels);
}

#[test]
fn the_padding_at_the_end_of_each_row_is_left_out() {
    // Two pixels of eight bytes in rows of twelve.
    let mut pixels = vec![0u8; 24];
    pixels[..8].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    pixels[12..20].copy_from_slice(&[9, 10, 11, 12, 13, 14, 15, 16]);
    let mut out = Vec::new();
    pack(&picture(2, 2, 12, pixels), None, &mut out).unwrap();
    assert_eq!(out, (1..=16).collect::<Vec<u8>>());
}

#[test]
fn the_last_row_needs_no_padding() {
    let mut out = Vec::new();
    // Rows of twelve bytes for eight of pixels, and the last row is not padded.
    pack(&picture(2, 2, 12, vec![7; 20]), None, &mut out).unwrap();
    assert_eq!(out.len(), 16);
}

#[test]
fn a_picture_that_is_cut_short_or_has_rows_that_do_not_fit_is_an_error() {
    let mut out = Vec::new();
    assert!(pack(&picture(2, 2, 8, vec![0; 15]), None, &mut out).is_err());
    assert!(pack(&picture(4, 1, 8, vec![0; 16]), None, &mut out).is_err());
    assert!(pack(&picture(2, 2, u32::MAX, vec![0; 16]), None, &mut out).is_err());
    assert!(pack(&picture(u32::MAX, 2, u32::MAX, vec![0; 16]), None, &mut out).is_err());
}

/// A picture of 4 by 3 pixels whose every byte is its own number.
fn numbered() -> Picture {
    picture(4, 3, 16, (0..48).collect())
}

#[test]
fn a_part_is_the_rows_and_columns_of_it_and_nothing_else() {
    let mut out = Vec::new();
    // Columns 1 and 2 of rows 1 and 2.
    let crop = Crop {
        x: 1,
        y: 1,
        width: 2,
        height: 2,
    };
    pack(&numbered(), Some(crop), &mut out).unwrap();
    let mut expected: Vec<u8> = (20..28).collect();
    expected.extend(36..44);
    assert_eq!(out, expected);
}

#[test]
fn a_part_that_is_the_whole_is_the_whole() {
    let mut whole = Vec::new();
    let mut part = Vec::new();
    let crop = Crop {
        x: 0,
        y: 0,
        width: 4,
        height: 3,
    };
    pack(&numbered(), None, &mut whole).unwrap();
    pack(&numbered(), Some(crop), &mut part).unwrap();
    assert_eq!(whole, part);
}

#[test]
fn a_part_that_is_not_inside_is_an_error_even_by_one_pixel() {
    let mut out = Vec::new();
    let crop = |x, y, width, height| Crop {
        x,
        y,
        width,
        height,
    };
    for outside in [
        crop(0, 0, 5, 3),
        crop(0, 0, 4, 4),
        crop(1, 0, 4, 3),
        crop(0, 1, 4, 3),
        crop(0, 0, 0, 3),
        crop(0, 0, 4, 0),
        crop(u32::MAX, 0, 2, 1),
        crop(0, 0, u32::MAX, 1),
    ] {
        assert!(
            pack(&numbered(), Some(outside), &mut out).is_err(),
            "{outside:?}"
        );
    }
}

#[test]
fn fitting_is_all_of_it_inside() {
    let crop = Crop {
        x: 2,
        y: 1,
        width: 2,
        height: 2,
    };
    assert!(crop.fits(4, 3));
    assert!(!crop.fits(3, 3));
    assert!(!crop.fits(4, 2));
}

#[test]
fn a_smaller_picture_is_in_the_corner_of_a_black_canvas() {
    // 1 by 2 pixels in a canvas of 2 by 3.
    let pixels = vec![1, 1, 1, 1, 2, 2, 2, 2];
    let mut out = Vec::new();
    fit(&picture(1, 2, 4, pixels), (2, 3), &mut out).unwrap();
    assert_eq!(
        out,
        vec![
            1, 1, 1, 1, 0, 0, 0, 0, //
            2, 2, 2, 2, 0, 0, 0, 0, //
            0, 0, 0, 0, 0, 0, 0, 0,
        ]
    );
}

#[test]
fn a_bigger_picture_is_cut_to_the_canvas() {
    // 3 by 2 pixels in a canvas of 2 by 1: the first two pixels of the first row.
    let pixels: Vec<u8> = (0..24).collect();
    let mut out = Vec::new();
    fit(&picture(3, 2, 12, pixels), (2, 1), &mut out).unwrap();
    assert_eq!(out, (0..8).collect::<Vec<u8>>());
}

#[test]
fn a_picture_of_the_size_of_the_canvas_is_as_it_is_and_one_that_is_cut_short_is_an_error() {
    let pixels: Vec<u8> = (0..16).collect();
    let mut out = vec![9];
    fit(&picture(2, 2, 8, pixels.clone()), (2, 2), &mut out).unwrap();
    assert_eq!(out, pixels);
    assert!(fit(&picture(2, 2, 8, vec![0; 4]), (2, 2), &mut out).is_err());
}

#[test]
fn a_frame_is_the_part_the_picture_or_the_picture_fitted_to_the_size_of_the_video() {
    // A picture of 2 by 2 with a different byte in each pixel.
    let pixels: Vec<u8> = (0..16).collect();
    let whole = picture(2, 2, 8, pixels.clone());
    let mut out = Vec::new();
    // A part is the part, though the picture is not the size of the video.
    let part = Crop {
        x: 1,
        y: 1,
        width: 1,
        height: 1,
    };
    frame(&whole, Some(part), (1, 1), &mut out).unwrap();
    assert_eq!(out, vec![12, 13, 14, 15]);
    // The size of the video: as it is.
    frame(&whole, None, (2, 2), &mut out).unwrap();
    assert_eq!(out, pixels);
    // Another size: in the corner of the canvas.
    frame(&whole, None, (3, 1), &mut out).unwrap();
    assert_eq!(out, vec![0, 1, 2, 3, 4, 5, 6, 7, 0, 0, 0, 0]);
}
