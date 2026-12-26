// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use super::*;

fn all() -> Supported {
    Supported {
        parametric: true,
        perceptual: true,
        primaries: vec![Primaries::Srgb, Primaries::Bt2020],
        transfers: vec![TransferFunction::Gamma22, TransferFunction::St2084Pq],
    }
}

#[test]
fn a_description_is_taken_only_if_every_part_of_it_is_supported() {
    let supported = all();
    assert!(supported.takes(Primaries::Srgb, TransferFunction::Gamma22));
    assert!(supported.takes(Primaries::Bt2020, TransferFunction::St2084Pq));
    assert!(!supported.takes(Primaries::DisplayP3, TransferFunction::Gamma22));
    assert!(!supported.takes(Primaries::Srgb, TransferFunction::Hlg));
    for lacking in [
        Supported {
            parametric: false,
            ..all()
        },
        Supported {
            perceptual: false,
            ..all()
        },
    ] {
        assert!(!lacking.takes(Primaries::Srgb, TransferFunction::Gamma22));
    }
}

#[test]
fn nothing_is_supported_until_the_compositor_says_so() {
    assert!(!Supported::default().takes(Primaries::Srgb, TransferFunction::Gamma22));
}

#[test]
fn the_darkest_luminance_is_scaled_back_from_ten_thousandths() {
    let luminance = Luminance {
        min: 50,
        max: 1000,
        reference: 203,
    };
    assert!((luminance.min_nits() - 0.005).abs() < 1e-12);
}
