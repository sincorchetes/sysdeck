use sysdeck_color::{Eotfs, Primaries};

use super::*;

fn hdr_monitor() -> Display {
    Display {
        bits: Some(10),
        gamma: Some(2.2),
        primaries: Some(Primaries {
            red: (0.708, 0.292),
            green: (0.170, 0.797),
            blue: (0.131, 0.046),
            white: (0.3127, 0.3290),
        }),
        hdr: Some(Hdr {
            eotfs: Eotfs {
                sdr: true,
                hdr_gamma: false,
                pq: true,
                hlg: false,
            },
            max_nits: Some(1000.0),
            average_nits: Some(600.0),
            min_nits: Some(0.05),
        }),
        bt2020: true,
    }
}

/// A screen of an HDR monitor on a driver that offers all that HDR needs.
fn complete() -> Screen {
    Screen {
        name: "DP-1".to_owned(),
        card: "card1".to_owned(),
        display: Some(hdr_monitor()),
        colorspaces: Some(vec!["Default".to_owned(), "BT2020_RGB".to_owned()]),
        hdr_metadata: true,
        max_bpc: Some((6, 12)),
        vrr_capable: Some(true),
        gamma_lut: Some(4096),
        degamma_lut: true,
        ctm: true,
    }
}

fn levels(screen: &Screen) -> Vec<Level> {
    findings(screen).iter().map(|found| found.level).collect()
}

#[test]
fn a_screen_that_has_all_that_hdr_needs_can_show_it_and_has_nothing_to_warn_of() {
    let screen = complete();
    assert!(hdr_possible(&screen));
    assert!(levels(&screen).iter().all(|level| *level == Level::Fine));
}

#[test]
fn each_thing_that_hdr_needs_is_asked_for_by_itself() {
    let without = |change: fn(&mut Screen)| {
        let mut screen = complete();
        change(&mut screen);
        hdr_possible(&screen)
    };
    assert!(!without(|s| s.hdr_metadata = false), "the metadata");
    assert!(!without(|s| s.colorspaces = None), "a colorspace");
    assert!(
        !without(|s| s.colorspaces = Some(vec!["Default".to_owned()])),
        "a wide one"
    );
    assert!(!without(|s| s.display = None), "an EDID");
    assert!(
        !without(|s| s.display.as_mut().unwrap().hdr = None),
        "a monitor that says nothing of HDR"
    );
    assert!(
        !without(|s| {
            let hdr = s.display.as_mut().unwrap().hdr.as_mut().unwrap();
            hdr.eotfs.pq = false;
        }),
        "a monitor with only the curve of SDR"
    );
}

#[test]
fn a_monitor_with_only_sdr_is_told_so_and_the_rest_of_the_driver_is_still_judged() {
    let mut screen = complete();
    screen.display.as_mut().unwrap().hdr = None;
    let found = findings(&screen);
    assert!(
        found
            .iter()
            .any(|f| f.level == Level::Warn && f.text.contains("SDR only"))
    );
    assert_eq!(found.iter().filter(|f| f.level == Level::Warn).count(), 1);
}

#[test]
fn a_card_without_a_table_of_gamma_or_a_too_small_one_cannot_take_the_night_light() {
    for size in [None, Some(0), Some(255)] {
        let mut screen = complete();
        screen.gamma_lut = size;
        let found = findings(&screen);
        assert!(
            found
                .iter()
                .any(|f| f.level == Level::Warn && f.text.contains("GAMMA_LUT")),
            "{size:?}"
        );
    }
    let mut screen = complete();
    screen.gamma_lut = Some(256);
    assert!(levels(&screen).iter().all(|level| *level == Level::Fine));
}

#[test]
fn eight_bits_are_not_enough_for_hdr_without_banding() {
    let mut screen = complete();
    screen.max_bpc = Some((6, 8));
    assert!(
        findings(&screen)
            .iter()
            .any(|f| f.text.contains("max bpc below 10"))
    );
    // It does not stop HDR from being possible: it says that it will band.
    assert!(hdr_possible(&screen));
}

#[test]
fn the_report_says_the_panel_the_curves_the_driver_and_the_verdict() {
    let text = render(&complete());
    for expected in [
        "-- DP-1 (card1)",
        "panel: 10 bits, gamma 2.2, R 0.708,0.292",
        "BT.2020",
        "hdr: SDR PQ ; at most 1000 nits, 600 on average, 0 at least",
        "Colorspace [Default, BT2020_RGB]",
        "max bpc 6 to 12",
        "gamma table 4096",
        "vrr capable",
        "HDR on this screen: possible",
    ] {
        assert!(text.contains(expected), "{expected:?} in\n{text}");
    }
}

#[test]
fn a_screen_of_which_nothing_is_known_says_so_and_never_that_hdr_is_possible() {
    let text = render(&Screen {
        name: "HDMI-A-1".to_owned(),
        card: "card0".to_owned(),
        ..Screen::default()
    });
    assert!(text.contains("panel: not known"), "{text}");
    assert!(text.contains("Colorspace [none]"), "{text}");
    assert!(
        text.contains("HDR on this screen: not possible as it is"),
        "{text}"
    );
    assert!(!text.contains("hdr:"), "{text}");
}
