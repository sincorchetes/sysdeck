#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::ffi::OsStr;
use std::path::Path;

use sysdeck_compositor::reexports::calloop::EventLoop;
use sysdeck_compositor::reexports::wayland_server::Display;

use super::*;
use crate::sync::ExplicitSync;

/// Display numbers of these tests: apart from those of `xsockets` (90xx), so that they can run together.
pub(super) const BASE: u32 = 9100;

pub(super) fn compositor(events: &EventLoop<'static, App>) -> State {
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

/// A compositor that offers the display `number`, with a program that is never started.
pub(super) fn offering(number: u32) -> (EventLoop<'static, App>, State) {
    let events = EventLoop::try_new().unwrap();
    let mut state = compositor(&events);
    state.offer_display(
        &events.handle(),
        &OsString::from("true"),
        number..=number,
        is_free, // sweeps what a test that was killed left
    );
    (events, state)
}

/// What the programs that the compositor starts are told of `DISPLAY`: nothing if it is taken away.
pub(super) fn display_of_programs(state: &State) -> Option<Option<OsString>> {
    state
        .command(OsStr::new("true"))
        .get_envs()
        .find(|(key, _)| *key == "DISPLAY")
        .map(|(_, value)| value.map(OsStr::to_os_string))
}

pub(super) fn files_of(number: u32) -> [bool; 2] {
    [
        Path::new(&format!("/tmp/.X11-unix/X{number}")).exists(),
        Path::new(&format!("/tmp/.X{number}-lock")).exists(),
    ]
}

fn ok(number: u32) -> Result<u32, Box<dyn Error>> {
    Ok(number)
}

fn refused(number: u32) -> Result<u32, Box<dyn Error>> {
    Err(format!("{number} is taken").into())
}

#[test]
fn the_first_display_that_is_free_and_binds_is_taken() {
    assert_eq!(first_that_binds(0..=DISPLAYS, |_| true, ok), Some(0));
    assert_eq!(first_that_binds(0..=DISPLAYS, |n| n >= 2, ok), Some(2));
    assert_eq!(
        first_that_binds(0..=DISPLAYS, |n| n == DISPLAYS, ok),
        Some(DISPLAYS)
    );
    assert_eq!(
        first_that_binds(0..=DISPLAYS, |n| n == DISPLAYS + 1, ok),
        None
    );
    assert_eq!(first_that_binds(0..=DISPLAYS, |_| false, ok), None);
}

#[test]
fn a_number_that_is_not_free_is_not_tried() {
    let tried = RefCell::new(Vec::new());
    let found = first_that_binds(
        0..=DISPLAYS,
        |n| n % 2 == 1,
        |n| {
            tried.borrow_mut().push(n);
            ok(n)
        },
    );
    assert_eq!(found, Some(1));
    assert_eq!(*tried.borrow(), [1]);
}

#[test]
fn a_number_that_cannot_be_bound_gives_way_to_the_next_free_one() {
    let tried = RefCell::new(Vec::new());
    let found = first_that_binds(
        0..=DISPLAYS,
        |n| n != 3,
        |n| {
            tried.borrow_mut().push(n);
            if n < 2 { refused(n) } else { ok(n) }
        },
    );
    assert_eq!(found, Some(2));
    assert_eq!(*tried.borrow(), [0, 1, 2]);
}

#[test]
fn when_none_binds_every_display_is_tried_once_and_there_is_none() {
    let tried = RefCell::new(0_u32);
    let found = first_that_binds(
        0..=DISPLAYS,
        |_| true,
        |n| {
            *tried.borrow_mut() += 1;
            refused(n)
        },
    );
    assert_eq!(found, None);
    assert_eq!(*tried.borrow(), DISPLAYS + 1);
}

#[test]
fn each_quick_stop_waits_twice_as_long_until_it_is_given_up() {
    let quick = Duration::from_secs(2);
    assert_eq!(after_stopping(quick, 0), Some((Duration::from_secs(1), 1)));
    assert_eq!(after_stopping(quick, 1), Some((Duration::from_secs(2), 2)));
    assert_eq!(after_stopping(quick, 2), Some((Duration::from_secs(4), 3)));
    assert_eq!(after_stopping(quick, 3), Some((Duration::from_secs(8), 4)));
    assert_eq!(after_stopping(quick, 4), None);
}

#[test]
fn a_program_that_ran_well_is_offered_again_with_the_stops_forgotten() {
    assert_eq!(
        after_stopping(HEALTHY, 4),
        Some((Duration::from_secs(1), 0))
    );
    assert_eq!(after_stopping(HEALTHY - Duration::from_millis(1), 4), None);
}

#[test]
fn an_offered_display_is_in_the_environment_of_the_programs_that_start_after_it() {
    let events = EventLoop::<App>::try_new().unwrap();
    let state = compositor(&events);
    assert_eq!(
        display_of_programs(&state),
        Some(None),
        "the host's is never passed on"
    );
    let (_events, state) = offering(BASE + 1);
    assert_eq!(
        display_of_programs(&state),
        Some(Some(OsString::from(":9101")))
    );
    assert_eq!(files_of(BASE + 1), [true, true]);
}

#[test]
fn stops_that_are_not_too_many_leave_the_display_on_offer() {
    let (_events, mut state) = offering(BASE + 2);
    for _ in 0..GIVE_UP_AFTER - 1 {
        state.satellite_stopped(Duration::from_secs(2));
    }
    assert_eq!(state.x_display.as_deref(), Some(OsStr::new(":9102")));
    assert!(state.x_server.is_some());
    assert_eq!(files_of(BASE + 2), [true, true]);
}

#[test]
fn giving_up_leaves_no_display_no_files_and_nothing_that_listens() {
    let (events, mut state) = offering(BASE + 3);
    let server = state.x_server.as_ref().unwrap();
    let mut tokens = server.watchers.clone();
    tokens.push(server.receiver);
    let handle = events.handle();
    assert!(
        tokens.iter().all(|token| handle.update(token).is_ok()),
        "they were not there to begin with"
    );
    for _ in 0..GIVE_UP_AFTER {
        state.satellite_stopped(Duration::from_secs(2));
    }
    assert_eq!(state.x_display, None);
    assert!(state.x_server.is_none());
    assert_eq!(files_of(BASE + 3), [false, false]);
    assert_eq!(
        display_of_programs(&state),
        Some(None),
        "the number is nobody's any more"
    );
    assert!(
        tokens.iter().all(|token| handle.update(token).is_err()),
        "something still listens"
    );
}

#[test]
fn giving_up_by_hand_is_the_same_and_can_be_done_twice() {
    let (_events, mut state) = offering(BASE + 4);
    state.give_up_x();
    state.give_up_x();
    assert_eq!(state.x_display, None);
    assert!(state.x_server.is_none());
    assert_eq!(files_of(BASE + 4), [false, false]);
    // And when X was never on offer there is nothing to undo.
    let events = EventLoop::<App>::try_new().unwrap();
    let mut never = compositor(&events);
    never.give_up_x();
    assert_eq!(never.x_display, None);
}

#[test]
fn a_stop_when_x_is_not_on_offer_is_ignored() {
    let events = EventLoop::<App>::try_new().unwrap();
    let mut state = compositor(&events);
    state.satellite_stopped(Duration::from_secs(1));
    assert_eq!(state.x_display, None);
}

#[test]
fn a_display_that_looked_free_and_was_taken_gives_way_to_the_next_one() {
    // Another program holds 9105: the look said it was free, the bind says it is not.
    let taken = XSockets::bind(BASE + 5).unwrap();
    let events = EventLoop::try_new().unwrap();
    let mut state = compositor(&events);
    state.offer_display(
        &events.handle(),
        &OsString::from("true"),
        BASE + 5..=BASE + 6,
        |_| true,
    );
    assert_eq!(state.x_display.as_deref(), Some(OsStr::new(":9106")));
    assert_eq!(files_of(BASE + 6), [true, true]);
    drop(taken);
    assert_eq!(files_of(BASE + 5), [false, false]);
}

#[test]
fn when_no_display_can_be_bound_there_is_no_x_and_no_display_in_the_environment() {
    let taken = XSockets::bind(BASE + 7).unwrap();
    let events = EventLoop::try_new().unwrap();
    let mut state = compositor(&events);
    state.offer_display(
        &events.handle(),
        &OsString::from("true"),
        BASE + 7..=BASE + 7,
        |_| true,
    );
    assert_eq!(state.x_display, None);
    assert!(state.x_server.is_none());
    assert_eq!(display_of_programs(&state), Some(None));
    drop(taken);
}

#[test]
fn a_source_of_the_loop_can_be_taken_away_from_inside_its_own_callback() {
    // What `give_up_x` does when the satellite's last stop arrives through the source that is removed.
    let mut events: EventLoop<'static, Option<RegistrationToken>> = EventLoop::try_new().unwrap();
    let handle = events.handle();
    let (sender, receiver) = channel::channel::<Duration>();
    let token = handle
        .insert_source(receiver, {
            let handle = handle.clone();
            move |_, (), data| {
                if let Some(token) = data.take() {
                    handle.remove(token);
                }
            }
        })
        .unwrap();
    let mut data = Some(token);
    sender.send(Duration::ZERO).unwrap();
    events
        .dispatch(Duration::from_millis(100), &mut data)
        .unwrap();
    assert!(data.is_none(), "the callback did not run");
    assert!(handle.disable(&token).is_err());
    let _ = sender.send(Duration::ZERO);
    events
        .dispatch(Duration::from_millis(10), &mut Some(token))
        .unwrap();
}

#[test]
fn the_program_is_the_satellite_unless_the_variable_names_another_or_says_none() {
    assert_eq!(
        program_named(None),
        Some(OsString::from("xwayland-satellite"))
    );
    assert_eq!(program_named(Some("".into())), None);
    assert_eq!(
        program_named(Some("/opt/x/satellite".into())),
        Some("/opt/x/satellite".into())
    );
    assert_eq!(program_named(Some(" ".into())), Some(" ".into()));
}
