#![allow(clippy::unwrap_used)]

use super::state::Why;
use super::*;
use sysdeck_color::{Eotfs, Hdr};

const SDR: u8 = 0b0001;
const PQ: u8 = 0b0100;
const HLG: u8 = 0b1000;

/// An EDID with a CTA extension that has the block of HDR static metadata (as the fork's tests make
/// it): the EOTFs, type 1, and the codes of the peak, the average and the black (0: not said).
fn edid(eotfs: u8, peak: u8, black: u8) -> Vec<u8> {
    // The block: the extended tag (7) with a length of 6, the type 6, and five bytes of payload.
    let block = [7 << 5 | 6, 6, eotfs, 1, peak, peak, black];
    // The extension: its tag, its revision, where its data blocks end (4 + 7), and a byte that is not read.
    let header = [0x02, 3, 11, 0];
    let extension = header.into_iter().chain(block).chain(std::iter::repeat(0));
    // The base block says in its byte 126 that one extension follows.
    let base = (0..128).map(|index| u8::from(index == 126));
    base.chain(extension.take(128)).collect()
}

fn capabilities(eotfs: u8, peak: u8, black: u8) -> Option<HdrCapabilities> {
    HdrCapabilities::from_edid(&edid(eotfs, peak, black))
}

fn display(pq: bool, hlg: bool, bt2020: bool) -> Display {
    Display {
        hdr: Some(Hdr {
            eotfs: Eotfs {
                sdr: true,
                pq,
                hlg,
                ..Eotfs::default()
            },
            ..Hdr::default()
        }),
        bt2020,
        ..Display::default()
    }
}

#[test]
fn only_the_mode_on_with_pq_and_bt2020_and_the_properties_wants_hdr() {
    let hdr10 = display(true, false, true);
    let with_hlg = display(true, true, true);
    let no_hdr_block = Display {
        hdr: None,
        bt2020: true,
        ..Display::default()
    };
    let pq = capabilities(SDR | PQ, 128, 20);
    let hlg_only = capabilities(SDR | HLG, 128, 20);
    // (name, mode, display, capabilities, wanted)
    let table = [
        ("mode off", Mode::Off, Some(&hdr10), pq.as_ref(), false),
        ("both present", Mode::On, Some(&hdr10), pq.as_ref(), true),
        ("pq and hlg", Mode::On, Some(&with_hlg), pq.as_ref(), true),
        ("no display", Mode::On, None, pq.as_ref(), false),
        (
            "no pq in the edid",
            Mode::On,
            Some(&display(false, false, true)),
            pq.as_ref(),
            false,
        ),
        (
            "pq without bt2020",
            Mode::On,
            Some(&display(true, false, false)),
            pq.as_ref(),
            false,
        ),
        (
            "hlg only",
            Mode::On,
            Some(&display(false, true, true)),
            hlg_only.as_ref(),
            false,
        ),
        (
            "no hdr block",
            Mode::On,
            Some(&no_hdr_block),
            pq.as_ref(),
            false,
        ),
        ("no properties", Mode::On, Some(&hdr10), None, false),
        (
            "properties without pq",
            Mode::On,
            Some(&hdr10),
            hlg_only.as_ref(),
            false,
        ),
        ("mode off, nothing", Mode::Off, None, None, false),
    ];
    for (name, mode, display, capabilities, wanted) in table {
        assert_eq!(
            wants_hdr(mode, display, capabilities).is_some(),
            wanted,
            "{name}"
        );
    }
}

#[test]
fn the_output_is_hdr10_with_the_luminance_the_monitor_says() {
    let hdr10 = display(true, false, true);
    let output = wants_hdr(Mode::On, Some(&hdr10), capabilities(PQ, 128, 20).as_ref()).unwrap();
    let black = 800.0 * (20.0f32 / 255.0).powi(2) / 100.0;
    assert_eq!(output.max_luminance, 800.0);
    assert!((output.min_luminance - black).abs() < 1e-6);
    let mut expected = HdrOutput::hdr10(800.0, output.min_luminance);
    expected.max_frame_average_light_level = 800.0;
    assert_eq!(output, expected);
}

#[test]
fn a_monitor_that_does_not_say_its_luminance_is_sent_none() {
    let hdr10 = display(true, false, true);
    let output = wants_hdr(Mode::On, Some(&hdr10), capabilities(PQ, 0, 0).as_ref()).unwrap();
    assert_eq!(output, HdrOutput::hdr10_unknown_light());
    // Four zeros: nothing of what is not known is made up.
    let lights = [
        output.max_luminance,
        output.min_luminance,
        output.max_content_light_level,
        output.max_frame_average_light_level,
    ];
    assert_eq!(lights, [0.0; 4]);
}

#[test]
fn the_light_is_sent_only_with_a_peak_that_is_a_number() {
    assert_eq!(hdr10_for(None, Some(0.1)), HdrOutput::hdr10_unknown_light());
    for broken in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            hdr10_for(Some(broken), None),
            HdrOutput::hdr10_unknown_light()
        );
    }
    assert_eq!(hdr10_for(Some(600.0), None), HdrOutput::hdr10(600.0, 0.0));
    assert_eq!(
        hdr10_for(Some(600.0), Some(0.05)),
        HdrOutput::hdr10(600.0, 0.05)
    );
    // The peak is kept to the bounds, and a black that is not a number is no black.
    assert_eq!(hdr10_for(Some(1.0), None).max_luminance, 50.0);
    assert_eq!(hdr10_for(Some(1e9), None).max_luminance, 10_000.0);
    assert_eq!(hdr10_for(Some(600.0), Some(f32::NAN)).min_luminance, 0.0);
}

#[test]
fn an_absurd_luminance_is_kept_to_the_bounds() {
    let hdr10 = display(true, false, true);
    // The code 255 is 50 · 2^(255/32), about 12 500: over the top of PQ; its black would be over 100.
    let output = wants_hdr(Mode::On, Some(&hdr10), capabilities(PQ, 255, 255).as_ref()).unwrap();
    assert_eq!(output.max_luminance, 10_000.0);
    assert_eq!(output.min_luminance, 1.0);
}

#[test]
fn what_is_not_a_number_or_is_out_of_range_is_bounded() {
    let range = (10.0, 20.0);
    let table = [
        (None, 15.0),
        (Some(f32::NAN), 15.0),
        (Some(f32::INFINITY), 15.0),
        (Some(f32::NEG_INFINITY), 15.0),
        (Some(-5.0), 10.0),
        (Some(10.0), 10.0),
        (Some(12.0), 12.0),
        (Some(20.0), 20.0),
        (Some(1e30), 20.0),
    ];
    for (value, expected) in table {
        assert_eq!(bounded(value, range, 15.0), expected, "{value:?}");
    }
}

#[test]
fn only_a_driven_output_is_driven_in_hdr() {
    let table = [
        (State::Sdr, false),
        (State::Trying, false),
        (State::Hdr, true),
        (State::Refused(Why::TestFailed), false),
        (State::Refused(Why::ModesetFailed), false),
    ];
    for (state, driven) in table {
        assert_eq!(driven_in_hdr(state), driven, "{state:?}");
    }
}

#[test]
fn ten_bits_are_asked_for_only_while_hdr_is_tried_or_driven() {
    let ten = [Fourcc::Xrgb2101010, Fourcc::Argb2101010];
    let eight = [Fourcc::Argb8888, Fourcc::Xrgb8888];
    let table = [
        (State::Sdr, eight),
        (State::Trying, ten),
        (State::Hdr, ten),
        (State::Refused(Why::TestFailed), eight),
        (State::Refused(Why::ModesetFailed), eight),
    ];
    for (state, formats) in table {
        assert_eq!(framebuffer_formats(state), formats, "{state:?}");
    }
}

#[test]
fn off_nothing_changes_for_any_monitor() {
    for pq in [false, true] {
        for bt2020 in [false, true] {
            let shown = display(pq, true, bt2020);
            let capabilities = capabilities(SDR | PQ | HLG, 128, 20);
            assert!(wants_hdr(Mode::Off, Some(&shown), capabilities.as_ref()).is_none());
        }
    }
}

#[test]
fn only_the_formats_of_ten_bits_are_ten_bit() {
    assert!(ten_bit(Fourcc::Xrgb2101010));
    assert!(ten_bit(Fourcc::Argb2101010));
    assert!(!ten_bit(Fourcc::Xrgb8888));
    assert!(!ten_bit(Fourcc::Argb8888));
    assert!(!ten_bit(Fourcc::Abgr16161616f));
}

#[test]
fn an_output_that_is_wanted_in_hdr_is_made_with_ten_bits_first_and_eight_bits_last() {
    assert_eq!(
        creation_formats(),
        [
            Fourcc::Xrgb2101010,
            Fourcc::Argb2101010,
            Fourcc::Argb8888,
            Fourcc::Xrgb8888
        ]
    );
}

#[test]
fn nothing_is_scanned_out_directly_in_hdr_and_everything_is_otherwise() {
    assert_eq!(frame_flags(State::Hdr), FrameFlags::empty());
    for state in [State::Sdr, State::Trying, State::Refused(Why::TestFailed)] {
        assert!(
            frame_flags(state).contains(FrameFlags::DEFAULT),
            "{state:?}"
        );
    }
}

/// The buffer we draw into has ten bits on every output that can, and a program has eight.
#[test]
fn outside_hdr_the_primary_plane_takes_a_buffer_of_another_format_than_ours() {
    assert!(!frame_flags(State::Hdr).contains(FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY));
    for state in [State::Sdr, State::Trying, State::Refused(Why::TestFailed)] {
        assert!(
            frame_flags(state).contains(FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY),
            "{state:?}"
        );
    }
}

#[test]
fn only_a_frame_seen_in_hdr_confirms_it_and_the_confirmation_stays() {
    assert!(frame_confirms_hdr(State::Hdr, false));
    assert!(frame_confirms_hdr(State::Hdr, true));
    assert!(frame_confirms_hdr(State::Sdr, true));
    for state in [
        State::Sdr,
        State::Trying,
        State::Refused(Why::ModesetFailed),
    ] {
        assert!(!frame_confirms_hdr(state, false), "{state:?}");
    }
}

#[test]
fn a_failed_commit_is_the_modeset_only_in_hdr_and_before_a_frame_was_seen() {
    assert!(failure_is_the_modeset(State::Hdr, false));
    assert!(!failure_is_the_modeset(State::Hdr, true));
    for state in [
        State::Sdr,
        State::Trying,
        State::Refused(Why::TestFailed),
        State::Refused(Why::ModesetFailed),
    ] {
        assert!(!failure_is_the_modeset(state, false), "{state:?}");
        assert!(!failure_is_the_modeset(state, true), "{state:?}");
    }
}
