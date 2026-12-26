// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a compositor that says too much, too little or what it must not is not believed in.

use super::*;

#[test]
fn a_done_that_never_said_the_size_tells_nothing() {
    let mut setup = setup(Script {
        no_size: true,
        ..what_it_gives()
    });
    let _session = setup.session("screen", false);
    setup.roundtrip();
    assert!(setup.app.constraints.is_empty());
}

#[test]
fn what_a_session_says_is_bounded() {
    // A message of the protocol is at most 4096 bytes, so a format has at most about 500 modifiers.
    let formats = (0..u32::try_from(MOST_FORMATS).unwrap() * 2)
        .map(|code| (code, vec![0; MOST_MODIFIERS + 100]))
        .chain([(0, vec![5])])
        .collect();
    let mut setup = setup(Script {
        formats,
        ..what_it_gives()
    });
    let _session = setup.session("screen", false);
    setup.roundtrip();
    let kept = &setup.app.constraints[0].1.formats;
    assert_eq!(kept.len(), MOST_FORMATS);
    assert!(
        kept.iter()
            .all(|format| format.modifiers.len() == MOST_MODIFIERS)
    );
    // The format that was said again is kept as it was first said.
    assert_eq!(kept[0].modifiers.first(), Some(&0));
}

#[test]
fn a_card_that_is_not_eight_bytes_is_no_card() {
    let mut setup = setup(Script {
        device_bytes: Some(vec![1, 2, 3]),
        ..what_it_gives()
    });
    let _session = setup.session("screen", false);
    setup.roundtrip();
    assert_eq!(setup.app.constraints[0].1.device, None);
}

#[test]
fn dropping_a_session_or_a_source_tells_the_compositor() {
    let mut setup = setup(what_it_gives());
    let (source, session) = setup.session("screen", false);
    drop((source, session));
    setup.roundtrip();
    let told = setup.told();
    assert!(told.contains(&Told::SessionDestroyed), "{told:?}");
    assert!(
        told.contains(&Told::SourceDestroyed(Of::Output)),
        "{told:?}"
    );
}

#[test]
fn dropping_the_state_lets_the_three_managers_go() {
    let mut setup = setup(what_it_gives());
    drop(setup.state.take());
    setup.roundtrip();
    let destroyed = setup
        .told()
        .into_iter()
        .filter(|told| *told == Told::ManagerDestroyed)
        .count();
    assert_eq!(destroyed, 3);
}

#[test]
fn what_a_session_says_after_it_stopped_is_not_looked_at() {
    let mut setup = setup(Script {
        then_stop: true,
        after_stop: true,
        ..what_it_gives()
    });
    let _session = setup.session("window", false);
    setup.roundtrip();
    assert_eq!(setup.app.stopped, ["window"]);
    assert_eq!(setup.app.constraints.len(), 1);
}
