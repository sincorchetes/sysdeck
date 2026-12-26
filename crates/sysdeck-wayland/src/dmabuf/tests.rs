// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::Receiver;

use wayland_client::EventQueue;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;

use super::*;
use crate::testing::dmabuf::{Seen, Told, start};

struct App;

crate::delegate_dmabuf!(App);

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

struct Setup {
    queue: EventQueue<App>,
    state: Option<DmabufState>,
    told: Receiver<Told>,
}

impl Setup {
    fn roundtrip(&mut self) {
        for _ in 0..3 {
            self.queue.roundtrip(&mut App).unwrap();
        }
    }

    fn told(&self) -> Vec<Told> {
        self.told.try_iter().collect()
    }

    fn state(&self) -> &DmabufState {
        self.state.as_ref().unwrap()
    }
}

fn bound_at(
    version: u32,
) -> (
    Result<DmabufState, BindError>,
    EventQueue<App>,
    Receiver<Told>,
) {
    let (socket, told) = start(version);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    (DmabufState::bind(&globals, &queue.handle()), queue, told)
}

fn setup() -> Setup {
    let (state, queue, told) = bound_at(5);
    Setup {
        queue,
        state: Some(state.unwrap()),
        told,
    }
}

fn pair() -> (UnixStream, UnixStream) {
    UnixStream::pair().unwrap()
}

#[test]
fn a_buffer_is_made_at_once_from_its_planes_and_the_parameters_are_let_go() {
    let mut setup = setup();
    let (fd, _other) = pair();
    let plane = Plane {
        fd: fd.as_fd(),
        offset: 64,
        stride: 7680,
    };
    let modifier = 0x0123_4567_89ab_cdef;
    let handle = setup.queue.handle();
    let buffer = setup
        .state()
        .buffer(&[plane], modifier, (1920, 1080), 0x3432_5258, &handle)
        .unwrap();
    setup.roundtrip();
    assert_ne!(buffer.id(), 0);
    assert!(buffer.as_proxy().is_alive());
    let told = setup.told();
    let planes = vec![Seen {
        index: 0,
        offset: 64,
        stride: 7680,
        modifier,
    }];
    let made = Told::Buffer {
        planes,
        size: (1920, 1080),
        format: 0x3432_5258,
    };
    assert_eq!(told, [made, Told::ParamsDestroyed]);
}

#[test]
fn each_plane_is_told_with_its_own_index() {
    let mut setup = setup();
    let (first, _a) = pair();
    let (second, _b) = pair();
    let planes = [
        Plane {
            fd: first.as_fd(),
            offset: 0,
            stride: 100,
        },
        Plane {
            fd: second.as_fd(),
            offset: 5,
            stride: 50,
        },
    ];
    let handle = setup.queue.handle();
    let _buffer = setup
        .state()
        .buffer(&planes, 0, (10, 10), 1, &handle)
        .unwrap();
    setup.roundtrip();
    let Told::Buffer { planes, .. } = &setup.told()[0] else {
        panic!("a buffer was made");
    };
    let seen: Vec<_> = planes
        .iter()
        .map(|p| (p.index, p.offset, p.stride))
        .collect();
    assert_eq!(seen, [(0, 0, 100), (1, 5, 50)]);
}

#[test]
fn what_is_not_a_buffer_is_refused_before_anything_is_sent() {
    let mut setup = setup();
    let (fd, _other) = pair();
    let plane = Plane {
        fd: fd.as_fd(),
        offset: 0,
        stride: 4,
    };
    let handle = setup.queue.handle();
    let state = setup.state();
    let refused = |planes: &[Plane<'_>], size| state.buffer(planes, 0, size, 1, &handle).err();
    assert_eq!(refused(&[], (10, 10)), Some(Refused::Planes));
    assert_eq!(refused(&[plane; 5], (10, 10)), Some(Refused::Planes));
    assert_eq!(refused(&[plane], (0, 10)), Some(Refused::Size));
    assert_eq!(refused(&[plane], (10, -1)), Some(Refused::Size));
    assert!(refused(&[plane; 4], (10, 10)).is_none());
    setup.roundtrip();
    // Only the last one, which is a buffer (of four planes), was sent to the compositor.
    let made: Vec<_> = setup
        .told()
        .into_iter()
        .filter(|told| matches!(told, Told::Buffer { planes, .. } if planes.len() == 4))
        .collect();
    assert_eq!(made.len(), 1);
}

#[test]
fn dropping_a_buffer_or_the_state_tells_the_compositor() {
    let mut setup = setup();
    let (fd, _other) = pair();
    let plane = Plane {
        fd: fd.as_fd(),
        offset: 0,
        stride: 4,
    };
    let handle = setup.queue.handle();
    let buffer = setup
        .state()
        .buffer(&[plane], 0, (1, 1), 1, &handle)
        .unwrap();
    drop(buffer);
    drop(setup.state.take());
    setup.roundtrip();
    let told = setup.told();
    assert!(told.contains(&Told::BufferDestroyed), "{told:?}");
    assert!(told.contains(&Told::GlobalDestroyed), "{told:?}");
}

#[test]
fn the_version_that_is_bound_is_the_compositors_up_to_five_and_not_less_than_three() {
    let (state, ..) = bound_at(3);
    assert_eq!(state.unwrap().version(), 3);
    let (state, ..) = bound_at(5);
    assert_eq!(state.unwrap().version(), 5);
    let (state, ..) = bound_at(6);
    assert_eq!(state.unwrap().version(), 5);
    let (state, ..) = bound_at(2);
    assert!(state.is_err());
}
