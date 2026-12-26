use sysdeck_client_toolkit::reexports::client::protocol::wl_output::{Mode, Subpixel, Transform};

use sysdeck_client_toolkit::dmabuf::{DmabufHandler, DmabufState};
use sysdeck_client_toolkit::reexports::client::globals::registry_queue_init;
use sysdeck_client_toolkit::reexports::client::{Connection, WEnum};
use sysdeck_wayland::image_copy_capture::{Format, ImageCopyCaptureState};
use sysdeck_wayland::testing::image_copy_capture::{Script, start};

use super::*;

fn said(width: u32, height: u32, device: Option<u64>, formats: &[(u32, &[u64])]) -> Said {
    Said {
        size: (width, height),
        device,
        formats: formats
            .iter()
            .map(|(code, modifiers)| Format {
                code: *code,
                modifiers: modifiers.to_vec(),
            })
            .collect(),
    }
}

#[test]
fn a_session_that_says_its_size_card_and_formats_is_known() {
    let mut seen = Seen::default();
    assert!(!seen.constraints_done());
    seen.said_constraints(said(1920, 1080, Some(226), &[(0x3432_5258, &[0, 7])]));
    assert!(seen.constraints_done());
    assert_eq!(seen.buffer_size(), (1920, 1080));
    assert_eq!(seen.device(), Some(226));
    assert_eq!(seen.offers().len(), 1);
    assert_eq!(seen.offers()[0].modifiers, [0, 7]);
    assert!(!seen.session_stopped());
}

#[test]
fn a_format_with_no_modifiers_is_not_an_offer() {
    let mut seen = Seen::default();
    seen.said_constraints(said(10, 10, None, &[(1, &[]), (2, &[0])]));
    let formats: Vec<u32> = seen.offers().iter().map(|offer| offer.format).collect();
    assert_eq!(formats, [2]);
}

#[test]
fn a_session_that_is_stopped_says_so() {
    let mut seen = Seen::default();
    seen.said_stopped();
    assert!(seen.session_stopped());
    assert!(!seen.constraints_done());
}

#[test]
fn a_new_round_replaces_what_was_said_before_and_a_stop_stays() {
    let mut seen = Seen::default();
    seen.said_constraints(said(100, 50, Some(1), &[(1, &[0])]));
    seen.said_stopped();
    // The screen changed: all of it comes again, and nothing of the old one is left.
    seen.said_constraints(said(200, 80, None, &[(2, &[0])]));
    assert_eq!(seen.buffer_size(), (200, 80));
    assert_eq!(seen.device(), None);
    let formats: Vec<u32> = seen.offers().iter().map(|offer| offer.format).collect();
    assert_eq!(formats, [2]);
    assert!(seen.session_stopped());
}

#[test]
fn a_new_session_forgets_the_old_one_and_how_its_frame_ended() {
    let mut seen = Seen::default();
    seen.said_constraints(said(10, 10, None, &[]));
    seen.said_stopped();
    seen.frame_is_ready();
    seen.start_session();
    assert!(!seen.constraints_done());
    assert!(!seen.session_stopped());
    assert_eq!(seen.buffer_size(), (0, 0));
    assert_eq!(seen.ended(), None);
}

#[test]
fn a_new_frame_forgets_how_the_last_ended_and_nothing_else() {
    let mut seen = Seen::default();
    seen.said_constraints(said(10, 10, None, &[]));
    seen.frame_is_ready();
    assert_eq!(seen.ended(), Some(Ended::Ready));
    seen.start_frame();
    assert_eq!(seen.ended(), None);
    assert!(seen.constraints_done());
}

#[test]
fn a_frame_ends_ready_resized_or_failed_with_the_reason() {
    let mut seen = Seen::default();
    seen.frame_is_ready();
    assert_eq!(seen.ended(), Some(Ended::Ready));
    // The buffer is not what the screen is now: it is made again.
    seen.frame_has_failed(FrameFailure::BufferConstraints);
    assert_eq!(seen.ended(), Some(Ended::Resized));
    seen.frame_has_failed(FrameFailure::Stopped);
    assert!(matches!(seen.ended(), Some(Ended::Failed(reason)) if reason.contains("Stopped")));
    seen.frame_has_failed(FrameFailure::Unknown);
    assert!(matches!(seen.ended(), Some(Ended::Failed(reason)) if reason.contains("Unknown")));
}

#[test]
fn what_the_handler_is_told_reaches_what_is_known_of_the_session_and_its_frame() {
    let mut seen = Seen::default();
    ImageCopyCaptureHandler::constraints(&mut seen, &(), said(640, 480, Some(7), &[(1, &[0, 3])]));
    assert!(seen.constraints_done());
    assert_eq!(seen.buffer_size(), (640, 480));
    assert_eq!(seen.device(), Some(7));
    assert_eq!(seen.offers()[0].modifiers, [0, 3]);
    assert!(!seen.session_stopped());
    ImageCopyCaptureHandler::stopped(&mut seen, &());
    assert!(seen.session_stopped());
    ImageCopyCaptureHandler::frame_ready(&mut seen, &());
    assert_eq!(seen.ended(), Some(Ended::Ready));
    ImageCopyCaptureHandler::frame_failed(&mut seen, &(), FrameFailure::BufferConstraints);
    assert_eq!(seen.ended(), Some(Ended::Resized));
}

/// A compositor of the test that gives a screen, and what a session of it says reaching `Seen`.
fn session_of_a_screen(script: Script) -> Seen {
    let (socket, _told) = start(script);
    let connection = Connection::from_socket(socket).expect("a connection over the socket");
    let (globals, mut queue) = registry_queue_init::<Seen>(&connection).expect("the globals");
    let qh = queue.handle();
    let state = ImageCopyCaptureState::bind(&globals, &qh).expect("the managers");
    let mut seen = Seen::default();
    for (name, version) in output_globals(&globals) {
        let index = seen.next_output();
        let proxy = globals
            .registry()
            .bind::<WlOutput, _, _>(name, version.min(4), &qh, index);
        seen.add_output(proxy);
    }
    queue.roundtrip(&mut seen).expect("the screens");
    let output = seen.output(0).expect("a screen").clone();
    let source = state.source_of_output(&output, &qh);
    let _session = state.create_session(&source, false, (), &qh);
    for _ in 0..3 {
        queue.roundtrip(&mut seen).expect("the compositor answers");
    }
    seen
}

#[test]
fn what_a_session_of_a_compositor_says_reaches_what_is_known_of_it() {
    let seen = session_of_a_screen(Script {
        size: (1280, 720),
        device: Some(226),
        formats: vec![(0x3432_5258, vec![0, 7])],
        ..Script::default()
    });
    assert!(seen.constraints_done());
    assert_eq!(seen.buffer_size(), (1280, 720));
    assert_eq!(seen.device(), Some(226));
    assert_eq!(seen.offers()[0].format, 0x3432_5258);
    assert!(!seen.session_stopped());
}

#[test]
fn a_session_that_the_compositor_stops_is_known_as_stopped() {
    let seen = session_of_a_screen(Script {
        size: (1280, 720),
        then_stop: true,
        ..Script::default()
    });
    assert!(seen.session_stopped());
}

#[test]
fn the_state_of_the_buffers_the_toolkit_is_given_is_the_one_the_capturer_asks() {
    let mut seen = Seen::default();
    let ours: *const DmabufState = &seen.dmabuf;
    let given: *const DmabufState = DmabufHandler::dmabuf_state(&mut seen);
    assert!(std::ptr::eq(ours, given));
}

fn geometry(x: i32, y: i32) -> wl_output::Event {
    wl_output::Event::Geometry {
        x,
        y,
        physical_width: 0,
        physical_height: 0,
        subpixel: WEnum::Value(Subpixel::Unknown),
        make: String::new(),
        model: String::new(),
        transform: WEnum::Value(Transform::Normal),
    }
}

#[test]
fn a_screen_tells_where_it_is_how_big_and_what_it_is_called() {
    let mut place = Place::default();
    place.apply(geometry(1920, -10));
    place.apply(wl_output::Event::Mode {
        flags: WEnum::Value(Mode::Current),
        width: 2560,
        height: 1440,
        refresh: 60_000,
    });
    place.apply(wl_output::Event::Name {
        name: "DP-1".to_owned(),
    });
    assert_eq!(
        place.screen(),
        Screen {
            name: "DP-1".to_owned(),
            position: (1920, -10),
            size: (2560, 1440),
        }
    );
}

#[test]
fn the_name_of_a_screen_is_cut_and_what_else_it_says_is_left() {
    let mut place = Place::default();
    place.apply(wl_output::Event::Name {
        name: "x".repeat(500),
    });
    assert_eq!(place.name.chars().count(), MOST_NAME);
    place.apply(wl_output::Event::Done);
    place.apply(wl_output::Event::Scale { factor: 2 });
    assert_eq!(place.position, (0, 0));
    assert_eq!(place.size, (0, 0));
}
