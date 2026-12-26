// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a compositor that repeats itself cannot make the program keep.

use super::super::data::{MOST_IN_FLIGHT, Watch};
use super::super::dispatch::push_once;
use super::super::types::{MOST_NAMES, Subject};

#[test]
fn a_watch_has_only_so_many_questions_open_and_gets_the_places_back() {
    let watch = Watch::new("window");
    let open: Vec<_> = (0..MOST_IN_FLIGHT)
        .map(|_| watch.ask(Subject::Preferred))
        .collect();
    assert!(open.iter().all(Option::is_some));
    assert!(watch.ask(Subject::Preferred).is_none());
    drop(open);
    assert!(watch.ask(Subject::Preferred).is_some());
}

#[test]
fn a_list_of_names_does_not_grow_past_its_limit_or_repeat() {
    let mut names = Vec::new();
    for _ in 0..3 {
        for name in 0..(MOST_NAMES * 2) {
            push_once(&mut names, name);
        }
    }
    assert_eq!(names.len(), MOST_NAMES);
    push_once(&mut names, 0);
    assert_eq!(names.len(), MOST_NAMES);
}

#[test]
fn each_reason_the_compositor_gives_is_told_as_its_own_failure() {
    use super::super::dispatch::failure_of;
    use super::super::types::Failure;
    use wayland_client::WEnum;
    use wayland_protocols::wp::color_management::v1::client::wp_image_description_v1::Cause;
    for (cause, failure) in [
        (Cause::Unsupported, Failure::Unsupported),
        (Cause::LowVersion, Failure::Unsupported),
        (Cause::OperatingSystem, Failure::System),
        (Cause::NoOutput, Failure::NoOutput),
    ] {
        assert_eq!(failure_of(WEnum::Value(cause)), failure);
    }
    assert_eq!(failure_of(WEnum::Unknown(99)), Failure::Other);
}
