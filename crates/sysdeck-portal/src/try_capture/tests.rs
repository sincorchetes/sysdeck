use super::*;

fn picture(format: u32, stride: u32, pixels: Vec<u8>) -> Picture {
    Picture {
        width: 2,
        height: 2,
        format,
        stride,
        pixels,
    }
}

#[test]
fn blue_green_red_pixels_come_out_as_red_green_blue() {
    // B, G, R, X for each pixel; rows of 8 bytes.
    let pixels = vec![1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 11, 12, 0];
    let ppm = to_ppm(&picture(XRGB8888, 8, pixels)).unwrap();
    let body = &ppm[b"P6\n2 2\n255\n".len()..];
    assert!(ppm.starts_with(b"P6\n2 2\n255\n"));
    assert_eq!(body, [3, 2, 1, 6, 5, 4, 9, 8, 7, 12, 11, 10]);
}

#[test]
fn red_green_blue_pixels_are_kept_in_order() {
    let pixels = vec![1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 11, 12, 0];
    let ppm = to_ppm(&picture(ABGR8888, 8, pixels)).unwrap();
    let body = &ppm[b"P6\n2 2\n255\n".len()..];
    assert_eq!(body, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
}

#[test]
fn the_padding_at_the_end_of_a_row_is_left_out() {
    // Rows of 12 bytes for 8 of pixels.
    let mut pixels = vec![0u8; 24];
    pixels[12..16].copy_from_slice(&[1, 2, 3, 0]);
    let ppm = to_ppm(&picture(XBGR8888, 12, pixels)).unwrap();
    let body = &ppm[b"P6\n2 2\n255\n".len()..];
    assert_eq!(body.len(), 12);
    assert_eq!(&body[6..9], [1, 2, 3]);
}

#[test]
fn a_cut_short_picture_or_an_unknown_format_is_an_error() {
    assert!(to_ppm(&picture(XRGB8888, 8, vec![0; 15])).is_err());
    assert!(to_ppm(&picture(0x1234, 8, vec![0; 16])).is_err());
}

#[test]
fn a_stride_that_overflows_is_an_error_and_not_a_panic() {
    let big = Picture {
        width: 2,
        height: 2,
        format: XRGB8888,
        stride: u32::MAX,
        pixels: vec![0; 16],
    };
    assert!(to_ppm(&big).is_err());
}
