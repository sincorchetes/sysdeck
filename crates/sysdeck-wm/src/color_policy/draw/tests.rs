#![allow(clippy::unwrap_used)]

use sysdeck_compositor::reexports::wayland_protocols::wp::color_management::v1::server::wp_color_manager_v1::{
    Primaries, TransferFunction,
};

use super::*;

fn named(primaries: Primaries, transfer: TransferFunction) -> ImageDescription {
    ImageDescription::named(primaries, transfer)
}

fn srgb() -> ImageDescription {
    ImageDescription::srgb()
}

fn hdr10() -> ImageDescription {
    ImageDescription::hdr10()
}

fn is_convert(draw: Draw) -> bool {
    matches!(draw, Draw::Convert(_))
}

#[test]
fn off_nothing_is_ever_converted() {
    for (surface, output) in [(srgb(), hdr10()), (hdr10(), srgb())] {
        assert_eq!(draw(Mode::Off, Some(&surface), &output), Draw::AsIs);
    }
}

#[test]
fn a_surface_that_says_nothing_is_drawn_as_it_is_on_a_screen_that_is_not_hdr() {
    let gamma = named(Primaries::Srgb, TransferFunction::Gamma22);
    let wide = named(Primaries::DisplayP3, TransferFunction::Gamma22);
    let hlg = named(Primaries::Bt2020, TransferFunction::Hlg);
    for output in [srgb(), gamma, wide, hlg] {
        assert_eq!(draw(Mode::On, None, &output), Draw::AsIs);
    }
}

#[test]
fn on_an_hdr_screen_a_surface_that_says_nothing_is_taken_for_srgb_primaries_with_gamma_22() {
    let gamma = named(Primaries::Srgb, TransferFunction::Gamma22);
    let wanted = gamma.conversion_to(&hdr10()).unwrap();
    assert_eq!(draw(Mode::On, None, &hdr10()), Draw::Convert(wanted));
    assert_eq!(
        draw(Mode::On, None, &hdr10()),
        draw(Mode::On, Some(&gamma), &hdr10())
    );
}

#[test]
fn on_an_hdr_screen_the_conversion_of_a_surface_that_says_nothing_has_the_white_of_sdr_at_203_nits()
{
    let conversion = match draw(Mode::On, None, &hdr10()) {
        Draw::Convert(conversion) => Some(conversion),
        Draw::AsIs => None,
    };
    let [red, green, blue] = conversion.unwrap().apply([1.0, 1.0, 1.0]);
    // The PQ code of 203 cd/m2 (BT.2408), of the three channels alike.
    for channel in [red, green, blue] {
        assert!((channel - 0.5806).abs() < 0.001, "{channel}");
    }
}

#[test]
fn with_the_mode_off_a_surface_that_says_nothing_is_never_converted() {
    assert_eq!(draw(Mode::Off, None, &hdr10()), Draw::AsIs);
}

#[test]
fn the_same_description_is_drawn_as_it_is() {
    for description in [srgb(), hdr10()] {
        assert_eq!(draw(Mode::On, Some(&description), &description), Draw::AsIs);
    }
}

#[test]
fn the_two_names_of_the_srgb_curve_are_the_same_color_space() {
    let power = named(Primaries::Srgb, TransferFunction::CompoundPower24);
    let curve = named(Primaries::Srgb, TransferFunction::Srgb);
    assert_eq!(draw(Mode::On, Some(&power), &curve), Draw::AsIs);
}

#[test]
fn srgb_against_gamma_22_with_the_same_primaries_is_drawn_as_it_is() {
    let gamma = named(Primaries::Srgb, TransferFunction::Gamma22);
    assert_eq!(draw(Mode::On, Some(&srgb()), &gamma), Draw::AsIs);
    assert_eq!(draw(Mode::On, Some(&gamma), &srgb()), Draw::AsIs);
    let p3 = named(Primaries::DisplayP3, TransferFunction::CompoundPower24);
    let p3_gamma = named(Primaries::DisplayP3, TransferFunction::Gamma22);
    assert_eq!(draw(Mode::On, Some(&p3), &p3_gamma), Draw::AsIs);
}

#[test]
fn another_gamut_is_converted_even_with_the_same_curve() {
    let p3 = named(Primaries::DisplayP3, TransferFunction::Gamma22);
    assert!(is_convert(draw(Mode::On, Some(&srgb()), &p3)));
    assert!(is_convert(draw(Mode::On, Some(&p3), &srgb())));
}

#[test]
fn srgb_on_an_hdr_screen_and_the_other_way_round_are_converted() {
    assert!(is_convert(draw(Mode::On, Some(&srgb()), &hdr10())));
    assert!(is_convert(draw(Mode::On, Some(&hdr10()), &srgb())));
}

#[test]
fn a_linear_surface_is_converted_to_an_sdr_screen() {
    let linear = named(Primaries::Srgb, TransferFunction::ExtLinear);
    assert!(is_convert(draw(Mode::On, Some(&linear), &srgb())));
}

#[test]
fn what_the_renderer_cannot_work_with_is_drawn_as_it_is() {
    let hlg = named(Primaries::Bt2020, TransferFunction::Hlg);
    let adobe = named(Primaries::AdobeRgb, TransferFunction::Gamma22);
    let mut custom = srgb();
    custom.named_primaries = None;
    for odd in [hlg, adobe, custom] {
        assert_eq!(draw(Mode::On, Some(&odd), &hdr10()), Draw::AsIs);
        assert_eq!(draw(Mode::On, Some(&hdr10()), &odd), Draw::AsIs);
    }
}

#[test]
fn the_conversion_is_the_one_of_the_two_descriptions() {
    let wanted = srgb().conversion_to(&hdr10()).unwrap();
    assert_eq!(
        draw(Mode::On, Some(&srgb()), &hdr10()),
        Draw::Convert(wanted)
    );
}

#[test]
fn a_picture_of_an_hdr_screen_is_made_for_srgb() {
    assert_eq!(picture_description(&hdr10()), srgb());
}

#[test]
fn a_picture_of_a_screen_that_is_not_hdr_is_made_for_what_the_screen_is() {
    let wide = named(Primaries::DisplayP3, TransferFunction::Gamma22);
    let gamma = named(Primaries::Srgb, TransferFunction::Gamma22);
    let hlg = named(Primaries::Bt2020, TransferFunction::Hlg);
    for output in [srgb(), gamma, wide, hlg] {
        assert_eq!(picture_description(&output), output);
    }
}

#[test]
fn what_is_converted_for_an_hdr_screen_is_not_for_a_picture_of_it() {
    let gamma = named(Primaries::Srgb, TransferFunction::Gamma22);
    for surface in [None, Some(&gamma)] {
        assert!(is_convert(draw(Mode::On, surface, &hdr10())));
        let picture = picture_description(&hdr10());
        assert_eq!(draw(Mode::On, surface, &picture), Draw::AsIs);
    }
}
