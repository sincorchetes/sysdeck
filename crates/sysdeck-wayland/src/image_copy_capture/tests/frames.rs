// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A picture that is asked for, and how the compositor answers it.

use wayland_client::WEnum;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::FailureReason;

use super::*;
use crate::testing::image_copy_capture::{Answer, Reason};

/// A session of a screen of the compositor of `script`, one picture asked for, and everything told.
fn one_picture(script: Script) -> (Setup, Session, Frame) {
    let mut setup = setup(script);
    let (_source, session) = setup.session("screen", false);
    setup.roundtrip();
    let buffer = setup.buffer(1920, 1080);
    let frame = session.capture(&buffer, (1920, 1080), "frame", &setup.queue.handle());
    setup.roundtrip();
    (setup, session, frame)
}

#[test]
fn a_picture_is_asked_for_with_its_buffer_and_all_of_it_damaged() {
    let (setup, _session, _frame) = one_picture(what_it_gives());
    assert_eq!(setup.app.ready, ["frame"]);
    assert!(setup.app.failed.is_empty());
    let told = setup.told();
    let asked = Told::Captured {
        attached: true,
        damage: (0, 0, 1920, 1080),
    };
    assert!(told.contains(&asked), "{told:?}");
}

#[test]
fn why_a_picture_did_not_come_is_told_as_a_reason_of_its_own() {
    for (reason, failure) in [
        (Reason::BufferConstraints, FrameFailure::BufferConstraints),
        (Reason::Stopped, FrameFailure::Stopped),
        (Reason::Unknown, FrameFailure::Unknown),
    ] {
        let script = Script {
            frame: Answer::Failed(reason),
            ..what_it_gives()
        };
        let (setup, _session, _frame) = one_picture(script);
        assert_eq!(setup.app.failed, [("frame", failure)]);
        assert!(setup.app.ready.is_empty());
    }
}

#[test]
fn a_reason_that_is_not_known_is_unknown() {
    assert_eq!(FrameFailure::of(WEnum::Unknown(99)), FrameFailure::Unknown);
    assert_eq!(
        FrameFailure::of(WEnum::Value(FailureReason::Stopped)),
        FrameFailure::Stopped
    );
}

#[test]
fn a_flood_of_damage_and_times_before_the_answer_changes_nothing() {
    let (setup, _session, _frame) = one_picture(Script {
        noise: true,
        ..what_it_gives()
    });
    assert_eq!(setup.app.ready, ["frame"]);
    assert!(setup.app.failed.is_empty());
}

#[test]
fn a_picture_ends_once_whatever_the_compositor_says_after() {
    for (frame, ready, failed) in [
        (Answer::Ready, 1, 0),
        (Answer::Failed(Reason::Stopped), 0, 1),
    ] {
        let (setup, _session, _frame) = one_picture(Script {
            frame,
            both: true,
            ..what_it_gives()
        });
        assert_eq!(setup.app.ready.len(), ready);
        assert_eq!(setup.app.failed.len(), failed);
    }
}

#[test]
fn a_compositor_that_does_not_answer_tells_nothing() {
    let (setup, _session, _frame) = one_picture(Script {
        frame: Answer::Silent,
        ..what_it_gives()
    });
    assert!(setup.app.ready.is_empty() && setup.app.failed.is_empty());
}

#[test]
fn dropping_a_picture_tells_the_compositor() {
    let (mut setup, _session, frame) = one_picture(what_it_gives());
    drop(frame);
    setup.roundtrip();
    assert!(setup.told().contains(&Told::FrameDestroyed));
}
