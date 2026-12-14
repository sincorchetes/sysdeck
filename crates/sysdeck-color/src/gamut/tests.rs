#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;

fn panel(red: (f32, f32), green: (f32, f32), blue: (f32, f32), white: (f32, f32)) -> Primaries {
    Primaries {
        red,
        green,
        blue,
        white,
    }
}

/// The panel of the monitor the user has, as its EDID says it.
fn wide() -> Primaries {
    panel(
        (0.664, 0.325),
        (0.308, 0.628),
        (0.142, 0.062),
        (0.3127, 0.3290),
    )
}

#[test]
fn a_panel_that_is_srgb_has_nothing_to_correct() {
    let srgb = panel(
        (0.640, 0.330),
        (0.300, 0.600),
        (0.150, 0.060),
        (0.3127, 0.3290),
    );
    assert_eq!(matrix(&srgb), None);
}

#[test]
fn each_row_adds_to_one_so_white_stays_white() {
    let m = matrix(&wide()).unwrap();
    for row in m.chunks(3) {
        assert!((row.iter().sum::<f64>() - 1.0).abs() < 1e-9, "{row:?}");
    }
}

#[test]
fn a_wider_panel_gets_the_colors_pulled_in() {
    let m = matrix(&wide()).unwrap();
    // The diagonal is below one (the panel's red is redder than sRGB's) and the rest is
    // what makes up for it, never so far that a color of sRGB falls outside the panel.
    assert!(m[0] < 1.0 && m[4] < 1.0);
    assert!(m.iter().all(|entry| *entry > -0.2 && *entry < 1.2), "{m:?}");
}

#[test]
fn a_panel_that_says_what_cannot_be_is_left_alone() {
    let flat = panel((0.3, 0.3), (0.3, 0.3), (0.3, 0.3), (0.3127, 0.3290));
    assert_eq!(matrix(&flat), None);
    let nan = panel((f32::NAN, 0.3), (0.3, 0.6), (0.15, 0.06), (0.3127, 0.3290));
    assert_eq!(matrix(&nan), None);
    let outside = panel((0.9, 0.9), (0.3, 0.6), (0.15, 0.06), (0.3127, 0.3290));
    assert_eq!(matrix(&outside), None);
}

#[test]
fn the_card_gets_sign_and_magnitude() {
    assert_eq!(word(1.0), 1 << 32);
    assert_eq!(word(0.0), 0);
    assert_eq!(word(-0.5), (1 << 63) | (1 << 31));
    assert_eq!(word(1e30), (2_147_483_647_u64) << 32);
}

#[test]
fn the_decoding_table_follows_the_srgb_curve() {
    let table = decoding(1024).unwrap();
    assert_eq!(table[0], 0);
    assert_eq!(table[1023], 65535);
    assert!(table.windows(2).all(|pair| pair[0] <= pair[1]));
    // 0.5 encoded is 0.2140 of the light.
    let middle = f64::from(table[512]) / 65535.0;
    assert!((middle - 0.2140).abs() < 0.005, "{middle}");
    assert_eq!(decoding(1), None);
    assert_eq!(decoding(crate::MAX_RAMP + 1), None);
}

#[test]
fn decoding_and_encoding_again_leaves_the_grays_as_they_were() {
    let plain = Ramp::new(1024, None, [1.0; 3]).unwrap();
    let after = after_matrix(&plain);
    let table = decoding(1024).unwrap();
    for level in (0..1024).step_by(37) {
        // The level through the table that makes it linear, and then through this one.
        let linear = f64::from(table[level]) / 65535.0;
        let at = (linear * 1023.0).round() as usize;
        let back = f64::from(after.green[at]) / 65535.0;
        let wanted = level as f64 / 1023.0;
        assert!(
            (back - wanted).abs() < 0.01,
            "{level}: {back} against {wanted}"
        );
    }
}

#[test]
fn the_night_light_still_dims_what_goes_through() {
    let warm = Ramp::new(256, None, [1.0, 0.8, 0.5]).unwrap();
    let after = after_matrix(&warm);
    assert!(after.blue[255] < after.green[255] && after.green[255] < after.red[255]);
    assert_eq!(after.red[255], 65535);
}
