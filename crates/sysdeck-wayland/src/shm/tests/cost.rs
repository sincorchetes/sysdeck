// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use super::*;

/// What a picture costs to hand over, by size: the zero fill of the canvas, the program's own drawing
/// (a fill that stands for it), and `submit` (the copy to the memory that the compositor reads).
/// Run it with `cargo test --release -p sysdeck-wayland shm::tests::cost -- --ignored --nocapture`.
#[test]
#[ignore = "a measure, not a test"]
fn cost_of_a_picture_by_size() {
    use std::time::Instant;

    let mut setup = setup();
    let mut pool = setup.pool(4096);
    for (width, height) in [(1920, 28), (800, 600), (1920, 1080), (3840, 2160)] {
        let frames: u32 = 30;
        let (mut canvas_time, mut paint_time, mut submit_time) = (0.0, 0.0, 0.0);
        for _ in 0..frames {
            let started = Instant::now();
            let mut canvas = pool
                .canvas(width, height, width * 4, PixelFormat::Argb8888)
                .unwrap();
            canvas_time += started.elapsed().as_secs_f64();
            let started = Instant::now();
            canvas.pixels_mut().fill(0x7f);
            paint_time += started.elapsed().as_secs_f64();
            let started = Instant::now();
            let buffer = pool.submit(canvas, &setup.queue.handle()).unwrap();
            submit_time += started.elapsed().as_secs_f64();
            drop(buffer);
        }
        let ms = |total: f64| total / f64::from(frames) * 1000.0;
        println!(
            "{width}x{height}: zero fill {:.2} ms, a fill {:.2} ms, submit {:.2} ms (the copy), {:.1} MiB",
            ms(canvas_time),
            ms(paint_time),
            ms(submit_time),
            f64::from(width * height * 4) / 1_048_576.0
        );
        setup.roundtrip();
    }
}
