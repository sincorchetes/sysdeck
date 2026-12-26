#![allow(clippy::unwrap_used)]

use super::*;
use crate::app::App;
use crate::sync::ExplicitSync;
use sysdeck_color::Primaries as Panel;
use sysdeck_compositor::output::{PhysicalProperties, Subpixel};
use sysdeck_compositor::reexports::calloop::EventLoop;
use sysdeck_compositor::reexports::wayland_server::Display as Wayland;

fn compositor() -> State {
    let events: EventLoop<'static, App> = EventLoop::try_new().unwrap();
    let display: Wayland<State> = Wayland::new().unwrap();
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

fn screen(name: &str) -> Output {
    Output::new(
        name.to_owned(),
        PhysicalProperties {
            size: (600, 340).into(),
            subpixel: Subpixel::Unknown,
            make: "test".into(),
            model: "test".into(),
            serial_number: String::new(),
        },
    )
}

/// A monitor whose corners are those of Display P3.
fn p3() -> Display {
    Display {
        primaries: Some(Panel {
            red: (0.680, 0.320),
            green: (0.265, 0.690),
            blue: (0.150, 0.060),
            white: (0.3127, 0.3290),
        }),
        ..Display::default()
    }
}

fn announced(state: &State) -> Vec<Primaries> {
    state.compat.color.state.supported().primaries.clone()
}

#[test]
fn a_new_state_announces_srgb_only() {
    assert_eq!(announced(&compositor()), [Primaries::Srgb]);
}

#[test]
fn asked_for_a_screen_with_the_primaries_of_p3_makes_p3_announced_and_its_going_takes_it_back() {
    let mut state = compositor();
    let output = screen("P3-1");
    describe_screen_for(&output, Some(&p3()), Mode::On, false);
    state.space.map_output(&output, (0, 0));
    state.refresh_color_support_for(Mode::On);
    assert_eq!(announced(&state), [Primaries::Srgb, Primaries::DisplayP3]);
    // Nothing changes when nothing does.
    state.refresh_color_support_for(Mode::On);
    assert_eq!(announced(&state), [Primaries::Srgb, Primaries::DisplayP3]);
    state.space.unmap_output(&output);
    state.refresh_color_support_for(Mode::On);
    assert_eq!(announced(&state), [Primaries::Srgb]);
}

#[test]
fn not_asked_for_the_same_screen_announces_nothing_more() {
    let mut state = compositor();
    let output = screen("P3-2");
    describe_screen_for(&output, Some(&p3()), Mode::Off, false);
    state.space.map_output(&output, (0, 0));
    state.refresh_color_support_for(Mode::Off);
    assert_eq!(announced(&state), [Primaries::Srgb]);
    // And turned off again after it was on.
    state.refresh_color_support_for(Mode::On);
    assert_eq!(announced(&state), [Primaries::Srgb, Primaries::DisplayP3]);
    state.refresh_color_support_for(Mode::Off);
    assert_eq!(announced(&state), [Primaries::Srgb]);
}

fn hdr_monitor() -> Display {
    Display {
        hdr: Some(sysdeck_color::Hdr {
            eotfs: sysdeck_color::Eotfs {
                pq: true,
                ..sysdeck_color::Eotfs::default()
            },
            ..sysdeck_color::Hdr::default()
        }),
        bt2020: true,
        ..Display::default()
    }
}

#[test]
fn a_screen_that_could_do_hdr_is_not_described_as_hdr_until_it_is_driven_so() {
    let hdr = hdr_monitor();
    let output = screen("HDR-1");
    describe_screen_for(&output, Some(&hdr), Mode::On, false);
    assert_eq!(description_on(&output), ImageDescription::srgb());
    describe_screen(&output, Some(&hdr));
    assert_eq!(description_on(&output), ImageDescription::srgb());
}

#[test]
fn a_screen_driven_in_hdr_is_hdr10_and_goes_back_to_what_it_was() {
    let hdr = hdr_monitor();
    let output = screen("HDR-2");
    describe_screen_for(&output, Some(&hdr), Mode::On, false);
    describe_screen_for(&output, Some(&hdr), Mode::On, true);
    assert_eq!(description_on(&output), ImageDescription::hdr10());
    describe_screen_for(&output, Some(&hdr), Mode::On, false);
    assert_eq!(description_on(&output), ImageDescription::srgb());
}

#[test]
fn not_asked_for_a_screen_driven_in_hdr_keeps_its_description() {
    let hdr = hdr_monitor();
    let output = screen("HDR-3");
    describe_screen_for(&output, Some(&hdr), Mode::Off, true);
    assert_eq!(description_on(&output), ImageDescription::srgb());
}

#[test]
fn a_screen_driven_in_hdr_that_does_not_say_it_takes_it_is_not_hdr10() {
    let output = screen("HDR-4");
    describe_screen_for(&output, Some(&p3()), Mode::On, true);
    assert_ne!(description_on(&output), ImageDescription::hdr10());
    describe_screen_for(&output, None, Mode::On, true);
    assert_eq!(description_on(&output), ImageDescription::srgb());
}

/// Run in the process that the test below starts, once with the variable and once without it: a screen
/// with the primaries of P3 comes, the programs are told of P3 if it was asked for, and it goes.
#[test]
fn child_a_screen_that_comes_and_goes_is_announced_by_the_environment() {
    if std::env::var_os("SYSDECK_TEST_ENV_CHILD").is_none() {
        return;
    }
    let asked = std::env::var_os(crate::color_policy::ASKED_FOR).is_some_and(|value| value == "1");
    let mut state = compositor();
    let output = screen("P3-child");
    describe_screen(&output, Some(&p3()));
    assert!(state.add_screen(&output));
    let with_p3 = if asked {
        vec![Primaries::Srgb, Primaries::DisplayP3]
    } else {
        vec![Primaries::Srgb]
    };
    assert_eq!(announced(&state), with_p3);
    state.remove_screen(&output);
    assert_eq!(announced(&state), [Primaries::Srgb]);
}

#[test]
fn the_environment_decides_what_the_screens_that_come_and_go_announce() {
    for value in [Some("1"), Some("0"), None] {
        crate::color_policy::tests::run_again_with(
            value,
            "color_management::wiring_tests::child_a_screen_that_comes_and_goes_is_announced_by_the_environment",
        );
    }
}

#[test]
fn a_picture_of_a_screen_driven_in_hdr_is_made_for_srgb_and_the_screen_for_hdr10() {
    let output = screen("HDR-5");
    describe_screen_for(&output, Some(&hdr_monitor()), Mode::On, true);
    assert_eq!(Target::Screen.of(&output), ImageDescription::hdr10());
    assert_eq!(Target::Picture.of(&output), ImageDescription::srgb());
}

#[test]
fn a_picture_of_a_screen_that_is_not_hdr_is_made_for_the_screen() {
    let output = screen("P3-5");
    describe_screen_for(&output, Some(&p3()), Mode::On, false);
    assert_eq!(Target::Picture.of(&output), Target::Screen.of(&output));
}
