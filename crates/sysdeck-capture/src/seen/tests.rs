use wayland_client::protocol::wl_output::{Mode, Subpixel, Transform};

use super::*;

type Session = ext_image_copy_capture_session_v1::Event;
type Frame = ext_image_copy_capture_frame_v1::Event;

fn formats(seen: &mut Seen, format: u32, modifiers: &[u64]) {
    let modifiers = modifiers.iter().flat_map(|m| m.to_ne_bytes()).collect();
    seen.session_event(Session::DmabufFormat { format, modifiers });
}

#[test]
fn a_session_that_says_its_size_card_formats_and_that_it_is_done_is_known() {
    let mut seen = Seen::default();
    assert!(!seen.constraints_done());
    seen.session_event(Session::BufferSize {
        width: 1920,
        height: 1080,
    });
    seen.session_event(Session::DmabufDevice {
        device: 226u64.to_ne_bytes().to_vec(),
    });
    formats(&mut seen, 0x3432_5258, &[0, 7]);
    assert!(!seen.constraints_done());
    seen.session_event(Session::Done);
    assert!(seen.constraints_done());
    assert_eq!(seen.buffer_size(), (1920, 1080));
    assert_eq!(seen.device(), Some(226u64.to_ne_bytes().to_vec()));
    assert_eq!(seen.offers().len(), 1);
    assert_eq!(seen.offers()[0].modifiers, [0, 7]);
    assert!(!seen.session_stopped());
}

#[test]
fn a_session_that_is_stopped_says_so() {
    let mut seen = Seen::default();
    seen.session_event(Session::Stopped);
    assert!(seen.session_stopped());
    assert!(!seen.constraints_done());
}

#[test]
fn what_is_said_again_after_done_replaces_what_was_said_before() {
    let mut seen = Seen::default();
    seen.session_event(Session::BufferSize {
        width: 100,
        height: 50,
    });
    formats(&mut seen, 1, &[0]);
    seen.session_event(Session::DmabufDevice { device: vec![1; 8] });
    seen.session_event(Session::Done);
    // The screen changed: the size comes again, and with it everything else.
    seen.session_event(Session::BufferSize {
        width: 200,
        height: 80,
    });
    assert_eq!(seen.buffer_size(), (200, 80));
    assert!(seen.offers().is_empty());
    assert_eq!(seen.device(), None);
    assert!(!seen.constraints_done());
}

#[test]
fn what_is_said_before_done_is_added_to_what_was_said() {
    let mut seen = Seen::default();
    seen.session_event(Session::BufferSize {
        width: 10,
        height: 10,
    });
    formats(&mut seen, 1, &[0]);
    seen.session_event(Session::BufferSize {
        width: 10,
        height: 10,
    });
    formats(&mut seen, 2, &[0]);
    assert_eq!(seen.offers().len(), 2);
}

#[test]
fn a_new_session_forgets_the_old_one_and_how_its_frame_ended() {
    let mut seen = Seen::default();
    seen.session_event(Session::BufferSize {
        width: 10,
        height: 10,
    });
    seen.session_event(Session::Done);
    seen.session_event(Session::Stopped);
    seen.frame_event(Frame::Ready);
    seen.start_session();
    assert!(!seen.constraints_done());
    assert!(!seen.session_stopped());
    assert_eq!(seen.buffer_size(), (0, 0));
    assert_eq!(seen.ended(), None);
}

#[test]
fn a_new_frame_forgets_how_the_last_ended_and_nothing_else() {
    let mut seen = Seen::default();
    seen.session_event(Session::Done);
    seen.frame_event(Frame::Ready);
    assert_eq!(seen.ended(), Some(Ended::Ready));
    seen.start_frame();
    assert_eq!(seen.ended(), None);
    assert!(seen.constraints_done());
}

#[test]
fn a_frame_ends_ready_resized_or_failed_with_the_reason() {
    let mut seen = Seen::default();
    seen.frame_event(Frame::Ready);
    assert_eq!(seen.ended(), Some(Ended::Ready));
    let failed = |reason| Frame::Failed {
        reason: WEnum::Value(reason),
    };
    // The buffer is not what the screen is now: it is made again.
    seen.frame_event(failed(FailureReason::BufferConstraints));
    assert_eq!(seen.ended(), Some(Ended::Resized));
    seen.frame_event(failed(FailureReason::Stopped));
    assert!(matches!(seen.ended(), Some(Ended::Failed(reason)) if reason.contains("Stopped")));
    seen.frame_event(failed(FailureReason::Unknown));
    assert!(matches!(seen.ended(), Some(Ended::Failed(reason)) if reason.contains("Unknown")));
}

#[test]
fn what_a_frame_says_that_is_not_how_it_ended_changes_nothing() {
    let mut seen = Seen::default();
    seen.frame_event(Frame::Transform {
        transform: WEnum::Value(Transform::Normal),
    });
    assert_eq!(seen.ended(), None);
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
