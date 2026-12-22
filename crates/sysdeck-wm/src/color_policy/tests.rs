#![allow(clippy::unwrap_used)]

use std::ffi::OsStr;

use super::*;
use sysdeck_color::{Eotfs, Hdr};

fn hdr_display(pq: bool, bt2020: bool) -> Display {
    Display {
        hdr: Some(Hdr {
            eotfs: Eotfs {
                sdr: true,
                pq,
                ..Eotfs::default()
            },
            ..Hdr::default()
        }),
        bt2020,
        ..Display::default()
    }
}

/// What the EDID makes of a panel with primaries of its own (a stand-in for the screen of the user).
fn of_the_panel() -> ImageDescription {
    ImageDescription {
        named_primaries: None,
        chromaticities: [
            [664_000, 325_000],
            [308_000, 628_000],
            [150_000, 60_000],
            [312_700, 329_000],
        ],
        transfer: TransferFunction::Gamma22,
        ..ImageDescription::srgb()
    }
}

fn described(mode: Mode, display: Option<&Display>, driven_in_hdr: bool) -> ImageDescription {
    output_description(
        mode,
        &Panel {
            display,
            driven_in_hdr,
        },
        of_the_panel(),
    )
}

#[test]
fn only_a_one_asks_for_it() {
    for (value, mode) in [
        (Some("1"), Mode::On),
        (Some("0"), Mode::Off),
        (Some(""), Mode::Off),
        (Some("true"), Mode::Off),
        (Some("yes"), Mode::Off),
        (Some("11"), Mode::Off),
        (Some(" 1"), Mode::Off),
        (None, Mode::Off),
    ] {
        assert_eq!(Mode::from_env(value.map(OsStr::new)), mode, "{value:?}");
    }
    assert_eq!(Mode::default(), Mode::Off);
}

#[test]
fn off_nothing_changes_whatever_the_monitor_says() {
    let hdr = hdr_display(true, true);
    for display in [None, Some(&Display::default()), Some(&hdr)] {
        for driven in [false, true] {
            assert_eq!(described(Mode::Off, display, driven), of_the_panel());
        }
    }
}

#[test]
fn a_screen_that_is_not_driven_in_hdr_is_never_described_as_hdr_however_much_it_could() {
    let hdr = hdr_display(true, true);
    assert_eq!(described(Mode::On, Some(&hdr), false), of_the_panel());
    assert_eq!(described(Mode::On, None, false), of_the_panel());
    assert_eq!(
        described(Mode::On, Some(&Display::default()), false),
        of_the_panel()
    );
}

#[test]
fn a_screen_driven_in_hdr_that_says_it_takes_pq_and_bt2020_is_hdr10() {
    let hdr = hdr_display(true, true);
    assert_eq!(
        described(Mode::On, Some(&hdr), true),
        ImageDescription::hdr10()
    );
}

#[test]
fn what_the_monitor_does_not_say_is_not_taken_for_hdr10_even_when_driven_in_hdr() {
    for display in [
        None,
        Some(hdr_display(true, false)),
        Some(hdr_display(false, true)),
        Some(Display {
            bt2020: true,
            ..Display::default()
        }),
    ] {
        assert_eq!(
            described(Mode::On, display.as_ref(), true),
            of_the_panel(),
            "{display:?}"
        );
    }
    // HLG alone is not PQ: the renderer has nothing for it.
    let hlg = Display {
        hdr: Some(Hdr {
            eotfs: Eotfs {
                hlg: true,
                ..Eotfs::default()
            },
            ..Hdr::default()
        }),
        bt2020: true,
        ..Display::default()
    };
    assert_eq!(described(Mode::On, Some(&hlg), true), of_the_panel());
}

fn p3() -> ImageDescription {
    ImageDescription::named(Primaries::DisplayP3, TransferFunction::Gamma22)
}

fn bt2020_sdr() -> ImageDescription {
    ImageDescription::named(Primaries::Bt2020, TransferFunction::Gamma22)
}

fn announced(supported: &Supported) -> (Vec<Primaries>, Vec<TransferFunction>) {
    (supported.primaries.clone(), supported.transfers.clone())
}

#[test]
fn off_or_with_no_screen_only_srgb_is_announced() {
    let today = announced(&Supported::default());
    let all = [ImageDescription::hdr10(), p3(), bt2020_sdr()];
    assert_eq!(announced(&supported(Mode::Off, &all)), today);
    assert_eq!(announced(&supported(Mode::Off, &[])), today);
    assert_eq!(announced(&supported(Mode::On, &[])), today);
}

#[test]
fn on_with_screens_that_show_nothing_wider_nothing_more_is_announced() {
    let today = announced(&Supported::default());
    for outputs in [
        vec![ImageDescription::srgb()],
        vec![of_the_panel()],
        vec![of_the_panel(), ImageDescription::srgb()],
    ] {
        assert_eq!(announced(&supported(Mode::On, &outputs)), today);
    }
}

#[test]
fn a_screen_with_the_primaries_of_p3_or_bt2020_by_name_announces_p3() {
    for output in [p3(), bt2020_sdr()] {
        let (primaries, transfers) = announced(&supported(Mode::On, &[output]));
        assert_eq!(primaries, [Primaries::Srgb, Primaries::DisplayP3]);
        assert_eq!(
            transfers,
            announced(&Supported::default()).1,
            "no new curve: PQ waits for a screen that is described with it"
        );
    }
}

#[test]
fn a_screen_described_with_pq_announces_bt2020_with_pq_and_p3() {
    let (primaries, transfers) = announced(&supported(Mode::On, &[ImageDescription::hdr10()]));
    assert_eq!(
        primaries,
        [Primaries::Srgb, Primaries::DisplayP3, Primaries::Bt2020]
    );
    assert!(transfers.contains(&TransferFunction::St2084Pq));
    assert!(transfers.contains(&TransferFunction::Gamma22));
    assert!(transfers.contains(&TransferFunction::CompoundPower24));
}

#[test]
fn several_screens_announce_the_union_with_no_set_twice() {
    let (primaries, transfers) = announced(&supported(
        Mode::On,
        &[
            ImageDescription::hdr10(),
            p3(),
            bt2020_sdr(),
            of_the_panel(),
            ImageDescription::hdr10(),
        ],
    ));
    let once = |wanted: Primaries| primaries.iter().filter(|p| **p == wanted).count() == 1;
    assert!(once(Primaries::Srgb) && once(Primaries::DisplayP3) && once(Primaries::Bt2020));
    assert_eq!(primaries.len(), 3);
    assert_eq!(
        transfers
            .iter()
            .filter(|t| **t == TransferFunction::St2084Pq)
            .count(),
        1
    );
}

#[test]
fn the_screens_of_today_never_make_on_announce_anything_but_srgb() {
    // The wiring of this piece: with nothing driven in HDR and the screen of the user, On is as Off.
    let monitors = [
        Some(hdr_display(true, true)),
        None,
        Some(Display::default()),
    ];
    for display in &monitors {
        let outputs = [described(Mode::On, display.as_ref(), false)];
        assert_eq!(
            announced(&supported(Mode::On, &outputs)),
            announced(&Supported::default())
        );
    }
}

/// What the environment of a process is cannot be changed from inside a test (that is not done without
/// `unsafe`), so the test runs this same binary again, once for each value, with the variable set.
const CHILD: &str = "SYSDECK_TEST_ENV_CHILD";

pub(crate) fn run_again_with(hdr: Option<&str>, test: &str) {
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .env_remove(ASKED_FOR);
    if let Some(value) = hdr {
        command.env(ASKED_FOR, value);
    }
    let out = command.output().unwrap();
    assert!(
        out.status.success(),
        "{hdr:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "the test was not run: {hdr:?}"
    );
}

/// Run in the process that the test below starts: it is `Mode::current` against the variable it was given.
#[test]
fn child_reads_the_variable_of_its_environment() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let asked = std::env::var_os(ASKED_FOR).is_some_and(|value| value == "1");
    let want = if asked { Mode::On } else { Mode::Off };
    assert_eq!(Mode::current(), want);
}

#[test]
fn the_variable_of_the_process_is_what_asks_for_it() {
    for value in [Some("1"), Some("0"), Some("true"), None] {
        run_again_with(
            value,
            "color_policy::tests::child_reads_the_variable_of_its_environment",
        );
    }
}
