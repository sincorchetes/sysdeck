#![allow(clippy::unwrap_used)]

use sysdeck_compositor::reexports::calloop::EventLoop;
use sysdeck_compositor::reexports::wayland_server::Display;

use super::*;
use crate::app::App;
use crate::sync::ExplicitSync;

fn compositor() -> State {
    let events: EventLoop<'static, App> = EventLoop::try_new().unwrap();
    let display: Display<State> = Display::new().unwrap();
    let sync = ExplicitSync::new(events.handle());
    State::new(
        &display.handle(),
        events.get_signal(),
        "unused".into(),
        sync,
        events.handle(),
    )
    .unwrap()
}

const AREA: Rect = Rect {
    x: 5,
    y: 6,
    width: 300,
    height: 200,
};

/// A compositor with a floating window that a drag carries, held at 30 and 10.
fn carrying(area: Rect) -> (State, WindowId) {
    let mut state = compositor();
    let window = WindowId(1);
    state.desktop.open(window).unwrap();
    state.desktop.float(window, area);
    state.toplevel_drag.carried = Some(Carried {
        window,
        offset: (30, 10),
        drag: None,
    });
    (state, window)
}

#[test]
fn the_window_goes_where_the_pointer_is_less_where_it_is_held() {
    let moved = placed(AREA, (500.0, 400.0).into(), (30, 10));
    assert_eq!((moved.x, moved.y), (470, 390));
    // The size is its own.
    assert_eq!((moved.width, moved.height), (300, 200));
}

#[test]
fn a_hold_that_goes_outside_is_saturated_and_not_a_panic() {
    let moved = placed(AREA, (f64::MAX, f64::MIN).into(), (i32::MIN, i32::MAX));
    assert_eq!(moved.x, i32::MAX);
    assert_eq!(moved.y, i32::MIN);
    let nan = placed(AREA, (f64::NAN, f64::NAN).into(), (0, 0));
    assert_eq!((nan.x, nan.y), (0, 0));
}

#[test]
fn the_window_that_is_carried_follows_the_pointer() {
    let (mut state, window) = carrying(AREA);
    assert_eq!(state.toplevel_drag.window(), Some(window));
    state.carry_dragged((500.0, 400.0).into());
    let area = state.desktop.floating_area(window).unwrap();
    assert_eq!(
        (area.x, area.y, area.width, area.height),
        (470, 390, 300, 200)
    );
    state.carry_dragged((10.0, 20.0).into());
    let area = state.desktop.floating_area(window).unwrap();
    assert_eq!((area.x, area.y), (-20, 10));
}

#[test]
fn a_window_that_has_not_drawn_is_left_where_it_is() {
    let (mut state, window) = carrying(Rect::default());
    state.carry_dragged((500.0, 400.0).into());
    assert_eq!(state.desktop.floating_area(window), Some(Rect::default()));
}

#[test]
fn nothing_follows_the_pointer_when_nothing_is_carried() {
    let mut state = compositor();
    let window = WindowId(1);
    state.desktop.open(window).unwrap();
    state.desktop.float(window, AREA);
    state.carry_dragged((500.0, 400.0).into());
    assert_eq!(state.desktop.floating_area(window), Some(AREA));
    assert_eq!(state.toplevel_drag.window(), None);
}

#[test]
fn when_the_drag_ends_the_window_stays_and_has_the_keyboard() {
    let (mut state, window) = carrying(AREA);
    state.desktop.open(WindowId(2)).unwrap();
    assert_eq!(state.desktop.focused(), Some(WindowId(2)));
    state.carry_dragged((500.0, 400.0).into());
    state.finish_toplevel_drag();
    assert_eq!(state.toplevel_drag.window(), None);
    assert_eq!(state.desktop.focused(), Some(window));
    // It is where it was let go.
    let area = state.desktop.floating_area(window).unwrap();
    assert_eq!((area.x, area.y), (470, 390));
}

#[test]
fn a_window_that_goes_is_not_carried_but_another_that_goes_changes_nothing() {
    let (mut state, window) = carrying(AREA);
    state.forget_dragged(WindowId(9));
    assert_eq!(state.toplevel_drag.window(), Some(window));
    state.forget_dragged(window);
    assert_eq!(state.toplevel_drag.window(), None);
}

#[test]
fn a_window_is_not_attached_while_the_pointer_is_not_held_by_a_drag() {
    let mut state = compositor();
    let window = WindowId(1);
    state.desktop.open(window).unwrap();
    state.attach_to_drag(None, window, (0, 0));
    assert_eq!(state.toplevel_drag.window(), None);
    // It stays as it was: tiled.
    assert_eq!(state.desktop.floating_area(window), None);
}

#[test]
fn a_window_that_is_held_floats_and_is_carried_from_then_on() {
    let mut state = compositor();
    let window = WindowId(1);
    state.desktop.open(window).unwrap();
    assert_eq!(state.desktop.floating_area(window), None);
    state.hold_window(None, window, (30, 10));
    assert_eq!(state.toplevel_drag.window(), Some(window));
    assert!(state.desktop.floating_area(window).is_some());
    let carried = state.toplevel_drag.carried.as_ref().unwrap();
    assert_eq!(carried.offset, (30, 10));
}

#[test]
fn a_window_that_floated_already_keeps_its_area_when_it_is_held() {
    let mut state = compositor();
    let window = WindowId(1);
    state.desktop.open(window).unwrap();
    state.desktop.float(window, AREA);
    state.hold_window(None, window, (0, 0));
    assert_eq!(state.desktop.floating_area(window), Some(AREA));
}
