use sysdeck_client_toolkit::reexports::client::protocol::wl_output::{Mode, Subpixel, Transform};

use std::os::unix::net::UnixStream;

use sysdeck_client_toolkit::dmabuf::{DmabufHandler, DmabufState};
use sysdeck_client_toolkit::reexports::client::Proxy;

use super::*;

#[test]
fn a_session_that_says_its_size_card_formats_and_that_it_is_done_is_known() {
    let mut seen = Seen::default();
    assert!(!seen.constraints_done());
    seen.said_size(1920, 1080);
    seen.said_device(Some(226));
    seen.said_format(0x3432_5258, vec![0, 7]);
    assert!(!seen.constraints_done());
    seen.said_done();
    assert!(seen.constraints_done());
    assert_eq!(seen.buffer_size(), (1920, 1080));
    assert_eq!(seen.device(), Some(226));
    assert_eq!(seen.offers().len(), 1);
    assert_eq!(seen.offers()[0].modifiers, [0, 7]);
    assert!(!seen.session_stopped());
}

#[test]
fn a_session_that_is_stopped_says_so() {
    let mut seen = Seen::default();
    seen.said_stopped();
    assert!(seen.session_stopped());
    assert!(!seen.constraints_done());
}

#[test]
fn what_is_said_again_after_done_replaces_what_was_said_before() {
    let mut seen = Seen::default();
    seen.said_size(100, 50);
    seen.said_format(1, vec![0]);
    seen.said_device(Some(1));
    seen.said_done();
    // The screen changed: the size comes again, and with it everything else.
    seen.said_size(200, 80);
    assert_eq!(seen.buffer_size(), (200, 80));
    assert!(seen.offers().is_empty());
    assert_eq!(seen.device(), None);
    assert!(!seen.constraints_done());
}

#[test]
fn what_is_said_before_done_is_added_to_what_was_said() {
    let mut seen = Seen::default();
    seen.said_size(10, 10);
    seen.said_format(1, vec![0]);
    seen.said_size(10, 10);
    seen.said_format(2, vec![0]);
    assert_eq!(seen.offers().len(), 2);
}

#[test]
fn a_new_session_forgets_the_old_one_and_how_its_frame_ended() {
    let mut seen = Seen::default();
    seen.said_size(10, 10);
    seen.said_done();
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
    seen.said_done();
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
    seen.frame_has_failed(WEnum::Value(FailureReason::BufferConstraints));
    assert_eq!(seen.ended(), Some(Ended::Resized));
    seen.frame_has_failed(WEnum::Value(FailureReason::Stopped));
    assert!(matches!(seen.ended(), Some(Ended::Failed(reason)) if reason.contains("Stopped")));
    seen.frame_has_failed(WEnum::Value(FailureReason::Unknown));
    assert!(matches!(seen.ended(), Some(Ended::Failed(reason)) if reason.contains("Unknown")));
}

/// A session and a frame of a connection that nobody answers: the handler is given them but
/// does not look at them.
fn inert() -> (ExtImageCopyCaptureSessionV1, ExtImageCopyCaptureFrameV1) {
    let (ours, _theirs) = UnixStream::pair().expect("a pair of sockets");
    let connection = Connection::from_socket(ours).expect("a connection over the socket");
    let backend = connection.backend().downgrade();
    (
        ExtImageCopyCaptureSessionV1::inert(backend.clone()),
        ExtImageCopyCaptureFrameV1::inert(backend),
    )
}

#[test]
fn what_the_toolkit_hands_over_reaches_what_is_known_of_the_session_and_its_frame() {
    let (session, frame) = inert();
    let mut seen = Seen::default();
    ImageCopyCaptureHandler::buffer_size(&mut seen, &session, 640, 480);
    ImageCopyCaptureHandler::dmabuf_device(&mut seen, &session, Some(7));
    ImageCopyCaptureHandler::dmabuf_format(&mut seen, &session, 1, vec![0, 3]);
    assert!(!seen.constraints_done());
    ImageCopyCaptureHandler::session_done(&mut seen, &session);
    assert!(seen.constraints_done());
    assert_eq!(seen.buffer_size(), (640, 480));
    assert_eq!(seen.device(), Some(7));
    assert_eq!(seen.offers()[0].modifiers, [0, 3]);
    assert!(!seen.session_stopped());
    ImageCopyCaptureHandler::session_stopped(&mut seen, &session);
    assert!(seen.session_stopped());
    ImageCopyCaptureHandler::frame_ready(&mut seen, &frame);
    assert_eq!(seen.ended(), Some(Ended::Ready));
    let reason = WEnum::Value(FailureReason::BufferConstraints);
    ImageCopyCaptureHandler::frame_failed(&mut seen, &frame, reason);
    assert_eq!(seen.ended(), Some(Ended::Resized));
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
