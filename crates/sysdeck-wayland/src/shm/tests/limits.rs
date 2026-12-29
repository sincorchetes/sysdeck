// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The limits of a pool and of a picture, and what the errors say.

use super::*;

#[test]
fn the_limits_are_what_they_are_said_to_be() {
    assert_eq!(MOST_BUFFER, 256 * 1024 * 1024);
    assert_eq!(MOST_POOL, 1024 * 1024 * 1024);
    assert_eq!(MOST_BUFFER, 268_435_456);
    assert_eq!(MOST_POOL, 1_073_741_824);
}

#[test]
fn each_error_says_what_it_is() {
    let io = std::io::Error::other("no memory");
    for (error, words) in [
        (Error::Size, "pixel"),
        (Error::TooBig, "bigger"),
        (Error::Full, "too many"),
        (Error::Memory(io), "no memory"),
        (Error::Busy, "still has"),
        (Error::Outside, "not inside"),
    ] {
        assert!(error.to_string().contains(words), "{error}");
    }
}

#[test]
fn a_picture_that_fits_exactly_is_made_without_growing_the_pool() {
    let mut setup = setup();
    // 30 by 30 pixels of four bytes: the pool is of exactly that, and may not be bigger.
    let mut pool = setup.pool(3600).limited(3600);
    let picture = setup.picture(&mut pool, 30, 30, 1);
    setup.roundtrip();
    let told = setup.told();
    assert!(!told.iter().any(|told| matches!(told, Told::PoolResized(_))));
    assert_eq!(made(&told).len(), 1);
    drop(picture);
}

#[test]
fn a_picture_of_exactly_the_most_is_made_and_one_row_more_is_too_big() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    // 16384 pixels of four bytes a row and 4096 rows: exactly `MOST_BUFFER` bytes.
    let exact = pool.canvas(16_384, 4096, 65_536, PixelFormat::Argb8888);
    assert_eq!(
        exact.map(|mut canvas| canvas.pixels_mut().len()).ok(),
        Some(MOST_BUFFER)
    );
    let more = pool.canvas(16_384, 4097, 65_536, PixelFormat::Argb8888);
    assert!(matches!(more, Err(Error::TooBig)));
    setup.roundtrip();
}
