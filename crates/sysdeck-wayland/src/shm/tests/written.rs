// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A buffer that is made once and written a part at a time.

use super::*;

fn buffer(setup: &Setup, pool: &mut Pool, width: i32, height: i32) -> Buffer {
    pool.buffer(
        width,
        height,
        width * 4,
        PixelFormat::Argb8888,
        &setup.queue.handle(),
    )
    .unwrap()
}

#[test]
fn a_buffer_is_made_with_the_memory_unwritten() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    let _buffer = buffer(&setup, &mut pool, 8, 4);
    setup.roundtrip();
    let told = setup.told();
    let made = made(&told);
    assert_eq!(made.len(), 1);
    assert_eq!((made[0].size, made[0].stride, made[0].sum), ((8, 4), 32, 0));
}

#[test]
fn what_is_written_is_where_it_was_asked_and_nothing_else_changes() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    let buffer = buffer(&setup, &mut pool, 8, 4);
    setup.roundtrip();
    pool.write(&buffer, 0, &[1, 2]).unwrap();
    pool.write(&buffer, 10, &[3]).unwrap();
    pool.write(&buffer, 126, &[4, 5]).unwrap();
    let mut wanted = vec![0; 128];
    wanted[..2].copy_from_slice(&[1, 2]);
    wanted[10] = 3;
    wanted[126..].copy_from_slice(&[4, 5]);
    assert_eq!(pool.contents(&buffer), wanted);
}

#[test]
fn two_buffers_do_not_write_over_each_other() {
    let setup = setup();
    let mut pool = setup.pool(4096);
    let (first, second) = (
        buffer(&setup, &mut pool, 8, 4),
        buffer(&setup, &mut pool, 8, 4),
    );
    pool.write(&first, 0, &[7; 128]).unwrap();
    pool.write(&second, 0, &[9; 128]).unwrap();
    assert_eq!(pool.contents(&first), vec![7; 128]);
    assert_eq!(pool.contents(&second), vec![9; 128]);
}

#[test]
fn a_buffer_that_the_compositor_has_is_not_written_until_it_lets_go() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    let surface = setup.surface();
    let buffer = buffer(&setup, &mut pool, 8, 4);
    assert!(!buffer.is_held());
    buffer.attach_to(&surface);
    assert!(buffer.is_held());
    assert!(matches!(pool.write(&buffer, 0, &[1]), Err(Error::Busy)));
    assert_eq!(pool.contents(&buffer), vec![0; 128]);
    setup.roundtrip();
    setup.control.send(Command::Release(0));
    setup.roundtrip();
    assert!(!buffer.is_held());
    pool.write(&buffer, 0, &[1]).unwrap();
    assert_eq!(pool.contents(&buffer)[0], 1);
}

#[test]
fn what_does_not_fit_in_the_buffer_is_refused() {
    let setup = setup();
    let mut pool = setup.pool(4096);
    let buffer = buffer(&setup, &mut pool, 8, 4);
    pool.write(&buffer, 128, &[]).unwrap();
    pool.write(&buffer, 127, &[1]).unwrap();
    for (at, bytes) in [(127, 2), (128, 1), (usize::MAX, 1), (usize::MAX, 0)] {
        let refused = pool.write(&buffer, at, &vec![1; bytes]);
        assert!(matches!(refused, Err(Error::Outside)), "{at} {bytes}");
    }
    assert_eq!(
        pool.contents(&buffer)[126],
        0,
        "nothing was written by the refused ones"
    );
}

#[test]
fn a_buffer_of_another_pool_is_not_written() {
    let setup = setup();
    let (mut mine, other) = (setup.pool(4096), setup.pool(4096));
    let buffer = buffer(&setup, &mut mine, 8, 4);
    assert!(matches!(other.write(&buffer, 0, &[1]), Err(Error::Outside)));
}

#[test]
fn the_memory_of_a_part_that_is_used_again_is_not_cleared() {
    let setup = setup();
    let mut pool = setup.pool(4096);
    let first = buffer(&setup, &mut pool, 8, 4);
    pool.write(&first, 0, &[9; 128]).unwrap();
    drop(first);
    let again = buffer(&setup, &mut pool, 8, 4);
    assert_eq!(pool.contents(&again), vec![9; 128]);
}

#[test]
fn a_size_that_is_not_a_picture_is_refused_before_anything_is_made() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    let handle = setup.queue.handle();
    let make = |pool: &mut Pool, width, height, stride| {
        pool.buffer(width, height, stride, PixelFormat::Xrgb8888, &handle)
    };
    assert!(matches!(make(&mut pool, 0, 4, 32), Err(Error::Size)));
    assert!(matches!(make(&mut pool, 8, 0, 32), Err(Error::Size)));
    assert!(matches!(make(&mut pool, 8, 4, 31), Err(Error::Size)));
    assert!(matches!(
        make(&mut pool, i32::MAX, 4, i32::MAX),
        Err(Error::TooBig)
    ));
    assert!(matches!(
        make(&mut pool, 8, i32::MAX, 32),
        Err(Error::TooBig)
    ));
    setup.roundtrip();
    assert!(made(&setup.told()).is_empty());
}
