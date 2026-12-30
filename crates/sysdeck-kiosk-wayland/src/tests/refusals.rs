//! What the server refuses, and the error that it says it with: the interface and the code, so that
//! a client that is refused for another reason is not taken for one that was refused for this.

use std::os::fd::AsFd;

use wayland_client::protocol::wl_shm::Format;
use wayland_protocols::xdg::shell::server::xdg_surface::Error as XdgSurfaceError;
use wayland_server::protocol::{wl_seat::Error as SeatError, wl_shm::Error as ShmError};

use super::client::{Client, Window, connected, memory, pattern};

#[test]
fn a_second_window_is_refused_with_the_code_of_a_role_that_is_already_there() {
    let mut client = connected();
    let _window = client.window();
    let qh = client.qh();
    let surface = client.compositor.create_surface(&qh, ());
    let shell = client.base.get_xdg_surface(&surface, &qh, ());
    let _second = shell.get_toplevel(&qh, ());
    let error = client.refused();
    assert_eq!(error.object_interface, "xdg_surface");
    assert_eq!(error.code, XdgSurfaceError::AlreadyConstructed as u32);
    assert!(Client::says(&error, "one window"), "{}", error.message);
}

#[test]
fn a_popup_is_refused_and_the_positioner_that_goes_with_it_is_not() {
    let mut client = connected();
    let window = client.window();
    let qh = client.qh();
    let positioner = client.base.create_positioner(&qh, ());
    client.roundtrip().unwrap();
    let _popup = window
        .shell
        .get_popup(Some(&window.shell), &positioner, &qh, ());
    let error = client.refused();
    assert_eq!(error.object_interface, "xdg_surface");
    assert_eq!(error.code, XdgSurfaceError::AlreadyConstructed as u32);
    assert!(Client::says(&error, "popups"), "{}", error.message);
}

#[test]
fn a_pointer_and_a_touch_screen_are_refused_because_the_seat_has_neither() {
    let mut client = connected();
    let _pointer = client.seat.get_pointer(&client.qh(), ());
    let error = client.refused();
    assert_eq!(
        (error.object_interface.as_str(), error.code),
        ("wl_seat", SeatError::MissingCapability as u32)
    );
    let mut client = connected();
    let _touch = client.seat.get_touch(&client.qh(), ());
    let error = client.refused();
    assert_eq!(
        (error.object_interface.as_str(), error.code),
        ("wl_seat", SeatError::MissingCapability as u32)
    );
}

#[test]
fn a_picture_before_the_configure_was_answered_is_refused_by_the_window() {
    let mut client = connected();
    let window = client.window();
    let buffer = client.buffer(&pattern(0, 10, 4, 40), 4096, (0, 10, 4, 40));
    window.surface.attach(Some(&buffer), 0, 0);
    window.surface.damage_buffer(0, 0, 10, 4);
    window.surface.commit();
    let error = client.refused();
    assert_eq!(
        (error.object_interface.as_str(), error.code),
        ("xdg_surface", XdgSurfaceError::UnconfiguredBuffer as u32)
    );
}

#[test]
fn an_answer_to_a_serial_that_was_never_sent_is_refused_and_an_old_one_answers_nothing() {
    let mut client = connected();
    let window = client.window();
    let sent = client.raw.serial.unwrap();
    window.shell.ack_configure(sent.wrapping_add(5));
    let error = client.refused();
    assert_eq!(
        (error.object_interface.as_str(), error.code),
        ("xdg_surface", XdgSurfaceError::InvalidSerial as u32)
    );
    // A serial from before: it is not an error, and it does not answer the configure that was sent.
    let mut client = connected();
    let window = client.window();
    let sent = client.raw.serial.unwrap();
    window.shell.ack_configure(sent.wrapping_sub(1));
    client.roundtrip().unwrap();
    let buffer = client.buffer(&pattern(0, 10, 4, 40), 4096, (0, 10, 4, 40));
    window.surface.attach(Some(&buffer), 0, 0);
    window.surface.commit();
    let error = client.refused();
    assert_eq!(error.code, XdgSurfaceError::UnconfiguredBuffer as u32);
}

#[test]
fn a_buffer_that_does_not_fit_its_pool_or_is_not_a_picture_is_refused_by_the_pool() {
    let wrong: [(i32, (i32, i32, i32, i32)); 7] = [
        (4096, (4090, 10, 4, 40)),
        (4096, (-1, 10, 4, 40)),
        (4096, (0, 0, 4, 40)),
        (4096, (0, 10, 0, 40)),
        (4096, (0, 10, 4, 39)),
        (4096, (0, 100_000, 4, 400_000)),
        (4096, (0, 10, 100_000, 40)),
    ];
    for (size, geometry) in wrong {
        let mut client = connected();
        let _buffer = client.buffer(&[0; 4096], size, geometry);
        let error = client.refused();
        assert_eq!(
            (error.object_interface.as_str(), error.code),
            ("wl_shm_pool", ShmError::InvalidStride as u32),
            "{geometry:?}"
        );
    }
}

#[test]
fn a_picture_of_more_than_a_picture_may_be_is_refused_and_one_of_exactly_that_is_not() {
    // 16384 pixels of four bytes in each row, 4096 rows: 256 MiB, the most.
    let mut client = connected();
    let pool = client
        .shm
        .create_pool(memory(&[0; 16]).as_fd(), 1 << 30, &client.qh(), ());
    let _largest = pool.create_buffer(0, 16_384, 4096, 65_536, Format::Xrgb8888, &client.qh(), ());
    client.roundtrip().unwrap();
    let _too_much = pool.create_buffer(0, 16_384, 4097, 65_536, Format::Xrgb8888, &client.qh(), ());
    let error = client.refused();
    assert_eq!(error.code, ShmError::InvalidStride as u32);
    assert!(Client::says(&error, "bigger"), "{}", error.message);
}

#[test]
fn a_format_that_is_not_offered_is_refused_with_the_code_of_a_format() {
    let mut client = connected();
    let pool = client
        .shm
        .create_pool(memory(&[0; 4096]).as_fd(), 4096, &client.qh(), ());
    let _buffer = pool.create_buffer(0, 10, 4, 40, Format::Abgr8888, &client.qh(), ());
    let error = client.refused();
    assert_eq!(
        (error.object_interface.as_str(), error.code),
        ("wl_shm_pool", ShmError::InvalidFormat as u32)
    );
}

#[test]
fn a_pool_that_is_not_one_that_is_kept_is_refused_by_the_shm() {
    for size in [0, -4, i32::MAX] {
        let mut client = connected();
        let _pool = client
            .shm
            .create_pool(memory(&[0; 16]).as_fd(), size, &client.qh(), ());
        let error = client.refused();
        assert_eq!(
            (error.object_interface.as_str(), error.code),
            ("wl_shm", ShmError::InvalidStride as u32),
            "{size}"
        );
    }
}

#[test]
fn a_pool_grows_and_does_not_shrink_or_pass_what_may_be() {
    let mut client = connected();
    let pool = client
        .shm
        .create_pool(memory(&[0; 16]).as_fd(), 4096, &client.qh(), ());
    pool.resize(8192);
    client.roundtrip().unwrap();
    // What did not fit before fits now.
    let _buffer = pool.create_buffer(4096, 10, 4, 40, Format::Xrgb8888, &client.qh(), ());
    client.roundtrip().unwrap();
    pool.resize(8192);
    client.roundtrip().unwrap();
    pool.resize(4096);
    let error = client.refused();
    assert_eq!(
        (error.object_interface.as_str(), error.code),
        ("wl_shm_pool", ShmError::InvalidFd as u32)
    );
    let mut client = connected();
    let pool = client
        .shm
        .create_pool(memory(&[0; 16]).as_fd(), 4096, &client.qh(), ());
    pool.resize(i32::MAX);
    assert_eq!(client.refused().code, ShmError::InvalidFd as u32);
}

#[test]
fn a_picture_that_the_file_does_not_have_is_refused_by_the_pool_and_ends_the_server() {
    let mut client = connected();
    let window = client.window();
    client.answer(&window);
    // The pool says 4096 bytes and the file has 100.
    let buffer = client.buffer(&[1; 100], 4096, (0, 10, 4, 40));
    window.surface.attach(Some(&buffer), 0, 0);
    window.surface.damage_buffer(0, 0, 10, 4);
    window.surface.commit();
    let error = client.refused();
    assert_eq!(
        (error.object_interface.as_str(), error.code),
        ("wl_shm_pool", ShmError::InvalidFd as u32)
    );
    assert_eq!(
        client.served.ended().unwrap_err(),
        "a picture was cut short"
    );
}

#[test]
fn what_is_harmless_is_accepted() {
    let mut client = connected();
    let window: Window = client.window();
    // A region, the opaque and input regions, a scale and a transform: none changes what is shown.
    let region = client.compositor.create_region(&client.qh(), ());
    region.add(0, 0, 10, 10);
    window.surface.set_opaque_region(Some(&region));
    window.surface.set_input_region(Some(&region));
    window.surface.set_buffer_scale(1);
    window.toplevel.set_title("title".to_owned());
    window.toplevel.set_app_id("app".to_owned());
    window.toplevel.set_fullscreen(None);
    client.roundtrip().unwrap();
}
