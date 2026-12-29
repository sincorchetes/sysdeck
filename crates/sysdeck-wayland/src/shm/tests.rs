// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::sync::mpsc::Receiver;

use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, EventQueue};

use super::*;
use crate::compositor::{CompositorHandler, CompositorState};
use crate::testing::output::{Command, Control, Made, Told, start};

/// A program that has nothing to be told but what shared memory gives.
struct App;

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &WlSurface, _: i32) {}
    fn frame(&mut self, _: &WlSurface, _: u32) {}
}

crate::delegate_shm!(App);
crate::delegate_compositor!(App);
impl crate::registry::Globals for App {
    fn global_added(
        &mut self,
        _: &wayland_client::protocol::wl_registry::WlRegistry,
        _: u32,
        _: &str,
        _: u32,
        _: &QueueHandle<Self>,
    ) {
    }
    fn global_removed(&mut self, _: u32, _: &QueueHandle<Self>) {}
}
crate::delegate_registry!(App);

struct Setup {
    queue: EventQueue<App>,
    shm: ShmState,
    compositor: CompositorState,
    control: Control,
    told: Receiver<Told>,
}

impl Setup {
    fn roundtrip(&mut self) {
        for _ in 0..4 {
            self.queue.roundtrip(&mut App).unwrap();
        }
    }

    fn pool(&self, size: usize) -> Pool {
        self.shm.pool(size, &self.queue.handle()).unwrap()
    }

    fn surface(&self) -> WlSurface {
        self.compositor.create_surface(&self.queue.handle())
    }

    /// What the compositor was told, with the pools and buffers only.
    fn told(&self) -> Vec<Told> {
        self.told.try_iter().collect()
    }

    /// A picture of `width` by `height` pixels, all of one byte, made and attached.
    fn picture(&mut self, pool: &mut Pool, width: i32, height: i32, byte: u8) -> Buffer {
        let mut canvas = pool
            .canvas(width, height, width * 4, PixelFormat::Argb8888)
            .unwrap();
        canvas.pixels_mut().fill(byte);
        pool.submit(canvas, &self.queue.handle()).unwrap()
    }
}

fn setup() -> Setup {
    let (socket, control, told) = start(Vec::new());
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let shm = ShmState::bind(&globals, &handle).unwrap();
    let compositor = CompositorState::bind(&globals, &handle).unwrap();
    let mut setup = Setup {
        queue,
        shm,
        compositor,
        control,
        told,
    };
    setup.roundtrip();
    setup
}

fn made(told: &[Told]) -> Vec<&Made> {
    told.iter()
        .filter_map(|told| match told {
            Told::Buffer(made) => Some(made),
            _ => None,
        })
        .collect()
}

#[test]
fn what_is_drawn_is_what_the_compositor_finds_in_the_memory() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    let _buffer = setup.picture(&mut pool, 10, 4, 7);
    setup.roundtrip();
    let told = setup.told();
    assert!(told.contains(&Told::Pool(4096)), "{told:?}");
    let made = made(&told);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].offset, 0);
    assert_eq!((made[0].size, made[0].stride), ((10, 4), 40));
    assert_eq!(made[0].format, 0, "Argb8888");
    assert_eq!(made[0].sum, 7 * 40 * 4);
    assert_eq!((made[0].first, made[0].last), (7, 7));
}

#[test]
fn a_picture_with_no_alpha_is_told_in_its_own_format() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    let canvas = pool.canvas(2, 2, 8, PixelFormat::Xrgb8888).unwrap();
    let _buffer = pool.submit(canvas, &setup.queue.handle()).unwrap();
    setup.roundtrip();
    assert_eq!(made(&setup.told())[0].format, 1, "Xrgb8888");
}

#[test]
fn a_canvas_starts_as_zero_even_after_another_was_drawn_in_the_same_memory() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    drop(setup.picture(&mut pool, 8, 8, 200));
    let mut canvas = pool.canvas(8, 8, 32, PixelFormat::Argb8888).unwrap();
    assert!(canvas.pixels_mut().iter().all(|byte| *byte == 0));
    assert_eq!(canvas.pixels_mut().len(), 32 * 8);
}

#[test]
fn what_is_not_a_picture_is_refused() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    let refused = |pool: &mut Pool, width, height, stride| {
        pool.canvas(width, height, stride, PixelFormat::Argb8888)
            .err()
    };
    assert!(matches!(refused(&mut pool, 0, 4, 16), Some(Error::Size)));
    assert!(matches!(refused(&mut pool, 4, 0, 16), Some(Error::Size)));
    assert!(matches!(refused(&mut pool, -4, 4, 16), Some(Error::Size)));
    assert!(matches!(refused(&mut pool, 4, 4, 15), Some(Error::Size)));
    assert!(matches!(
        refused(&mut pool, 4, i32::MAX, 16),
        Some(Error::TooBig)
    ));
    assert!(matches!(
        refused(&mut pool, i32::MAX, 4, i32::MAX),
        Some(Error::TooBig)
    ));
    assert!(refused(&mut pool, 4, 4, 16).is_none());
    setup.roundtrip();
}

#[test]
fn two_pictures_that_are_held_do_not_share_memory() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    let first = setup.picture(&mut pool, 10, 10, 1);
    let second = setup.picture(&mut pool, 10, 10, 2);
    setup.roundtrip();
    let told = setup.told();
    let made = made(&told);
    assert_eq!((made[0].offset, made[1].offset), (0, 400));
    assert_eq!((made[0].first, made[1].first), (1, 2));
    drop((first, second));
}

#[test]
fn memory_is_used_again_only_when_the_program_and_the_compositor_have_let_go() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    let surface = setup.surface();
    let first = setup.picture(&mut pool, 10, 10, 1);
    first.attach_to(&surface);
    drop(first);
    // The program let go but the compositor still has it: the next picture is elsewhere.
    let second = setup.picture(&mut pool, 10, 10, 2);
    setup.roundtrip();
    let told = setup.told();
    assert_eq!(made(&told)[1].offset, 400, "{told:?}");
    assert!(!told.contains(&Told::BufferDestroyed(0)), "{told:?}");
    drop(second);
    // Now the compositor lets go: the first is destroyed and its memory is free.
    setup.control.send(Command::Release(0));
    setup.roundtrip();
    assert!(setup.told().contains(&Told::BufferDestroyed(0)));
    let third = setup.picture(&mut pool, 10, 10, 3);
    setup.roundtrip();
    assert_eq!(made(&setup.told())[0].offset, 0);
    drop(third);
}

#[test]
fn a_picture_that_was_never_attached_is_free_as_soon_as_it_is_let_go() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    drop(setup.picture(&mut pool, 10, 10, 1));
    let again = setup.picture(&mut pool, 10, 10, 2);
    setup.roundtrip();
    let told = setup.told();
    assert!(told.contains(&Told::BufferDestroyed(0)), "{told:?}");
    assert_eq!(made(&told)[1].offset, 0);
    drop(again);
}

#[test]
fn a_release_that_comes_twice_or_for_a_picture_that_is_still_held_is_harmless() {
    let mut setup = setup();
    let mut pool = setup.pool(4096);
    let surface = setup.surface();
    let held = setup.picture(&mut pool, 4, 4, 9);
    held.attach_to(&surface);
    setup.control.send(Command::Release(0));
    setup.control.send(Command::Release(0));
    setup.roundtrip();
    // The program still has the buffer, so it was not destroyed, and its memory is not given away.
    let next = setup.picture(&mut pool, 4, 4, 1);
    setup.roundtrip();
    assert_eq!(made(&setup.told())[1].offset, 64);
    drop((held, next));
}

#[test]
fn the_pool_grows_to_hold_what_is_drawn() {
    let mut setup = setup();
    let mut pool = setup.pool(1);
    assert_eq!(pool.size(), 1);
    let _picture = setup.picture(&mut pool, 100, 100, 1);
    assert!(pool.size() >= 40_000);
    setup.roundtrip();
    let told = setup.told();
    assert!(
        told.iter()
            .any(|told| matches!(told, Told::PoolResized(size) if *size >= 40_000)),
        "{told:?}"
    );
}

#[test]
fn a_pool_that_would_be_bigger_than_it_may_is_full() {
    let mut setup = setup();
    let mut pool = setup.pool(1).limited(5_000);
    let held = setup.picture(&mut pool, 30, 30, 1);
    let mut canvas = pool.canvas(30, 30, 120, PixelFormat::Argb8888).unwrap();
    canvas.pixels_mut().fill(1);
    let full = pool.submit(canvas, &setup.queue.handle());
    assert!(matches!(full, Err(Error::Full)));
    drop(held);
}

#[test]
fn dropping_the_pool_lets_it_go() {
    let mut setup = setup();
    drop(setup.pool(4096));
    setup.roundtrip();
    assert!(setup.told().contains(&Told::PoolDestroyed));
}

#[test]
fn slots_are_counted_as_the_pool_gives_and_takes_them() {
    let mut slots = slots::Slots::default();
    assert_eq!(slots.end(), 0);
    let (first, at) = slots.append(100);
    assert_eq!((first, at), (0, 0));
    let (second, at) = slots.append(50);
    assert_eq!((second, at), (1, 100));
    assert_eq!(slots.end(), 150);
    assert_eq!(slots.in_use(), 2);
    assert!(slots.reuse(10).is_none());
    // The compositor has the first and the program lets go of it: it is not free until it releases.
    slots.attached(first);
    assert!(!slots.dropped(first));
    assert!(slots.released(first));
    assert_eq!(slots.in_use(), 1);
    assert_eq!(slots.reuse(60), Some((0, 0)));
    assert!(slots.reuse(1_000).is_none());
}

mod cost;
mod limits;
mod written;
