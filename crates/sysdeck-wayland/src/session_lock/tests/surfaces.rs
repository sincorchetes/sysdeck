// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The lock surfaces: what is answered, what is cut, and what is refused before it is sent.

use super::*;

#[test]
fn each_configure_is_answered_in_order_and_then_told_with_the_tag_of_the_surface() {
    let mut setup = setup(Reply::Silent, &[(1920, 1080), (1280, 720)]);
    let lock = setup.lock();
    let _surface = setup.surface(&lock, &setup.output, "screen").unwrap();
    setup.roundtrip();
    assert_eq!(
        setup.app.heard,
        ["configure screen 1920x1080", "configure screen 1280x720"]
    );
    assert_eq!(
        setup.told(),
        [
            Told::LockAsked,
            Told::SurfaceMade,
            Told::Acked(1),
            Told::Acked(2)
        ]
    );
}

#[test]
fn a_size_that_is_not_a_screen_is_cut() {
    let mut setup = setup(Reply::Silent, &[(u32::MAX, MOST_SIZE)]);
    let lock = setup.lock();
    let _surface = setup.surface(&lock, &setup.output, "screen").unwrap();
    setup.roundtrip();
    let most = MOST_SIZE;
    assert_eq!(setup.app.heard, [format!("configure screen {most}x{most}")]);
}

#[test]
fn nothing_is_answered_or_told_after_the_lock_is_finished() {
    let mut setup = setup(Reply::Finished, &[(100, 100)]);
    let lock = setup.lock();
    setup.roundtrip();
    let _surface = setup.surface(&lock, &setup.output, "screen").unwrap();
    setup.roundtrip();
    assert_eq!(setup.app.heard, ["finished lock"]);
    assert!(
        !setup
            .told()
            .iter()
            .any(|told| matches!(told, Told::Acked(_)))
    );
}

#[test]
fn a_second_surface_for_an_output_is_refused_before_it_is_sent() {
    let mut setup = setup(Reply::Silent, &[]);
    let lock = setup.lock();
    let first = setup.surface(&lock, &setup.output, "one").unwrap();
    assert!(matches!(
        setup.surface(&lock, &setup.output, "two"),
        Err(Refused::Duplicate)
    ));
    setup.roundtrip();
    assert_eq!(setup.told(), [Told::LockAsked, Told::SurfaceMade]);
    // Once the first one is gone the output may have another.
    drop(first);
    assert!(setup.surface(&lock, &setup.output, "three").is_ok());
}

#[test]
fn another_output_has_its_own_surface() {
    let mut setup = setup(Reply::Silent, &[]);
    let lock = setup.lock();
    let other = setup.another_output();
    let _first = setup.surface(&lock, &setup.output, "one").unwrap();
    let _second = setup.surface(&lock, &other, "two").unwrap();
    setup.roundtrip();
    let made = setup
        .told()
        .iter()
        .filter(|t| **t == Told::SurfaceMade)
        .count();
    assert_eq!(made, 2);
}

#[test]
fn only_so_many_surfaces_are_held() {
    let mut setup = setup(Reply::Silent, &[]);
    let lock = setup.lock();
    let outputs: Vec<_> = (0..=MOST_SURFACES)
        .map(|_| setup.another_output())
        .collect();
    let mut kept = Vec::new();
    for output in &outputs[..MOST_SURFACES] {
        kept.push(setup.surface(&lock, output, "s").unwrap());
    }
    let last = &outputs[MOST_SURFACES];
    assert!(matches!(
        setup.surface(&lock, last, "s"),
        Err(Refused::TooMany)
    ));
    kept.pop();
    assert!(setup.surface(&lock, last, "s").is_ok());
    setup.roundtrip();
}

#[test]
fn dropping_a_surface_takes_it_down_and_its_wl_surface_goes_after() {
    let mut setup = setup(Reply::Silent, &[]);
    let lock = setup.lock();
    drop(setup.surface(&lock, &setup.output, "screen").unwrap());
    setup.roundtrip();
    assert!(setup.told().contains(&Told::SurfaceDestroyed));
}

#[test]
fn a_commit_goes_to_the_surface_that_is_drawn_on() {
    let mut setup = setup(Reply::Silent, &[]);
    let lock = setup.lock();
    let surface = setup.surface(&lock, &setup.output, "screen").unwrap();
    surface.commit();
    setup.roundtrip();
    assert!(setup.told().contains(&Told::Committed));
}
