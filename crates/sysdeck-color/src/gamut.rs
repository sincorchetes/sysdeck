//! Showing what is meant for sRGB on a panel whose primaries are wider: the matrix that takes
//! the colors of sRGB to the panel's own, and the two tables of the card that go around it.
//!
//! The card does it on what it sends, in this order: a table that makes the levels linear
//! (`DEGAMMA_LUT`), the matrix (`CTM`), and a table that encodes again (`GAMMA_LUT`). With the
//! sRGB curve on both sides the grays are shown as they were, and only the colors change.

use crate::edid::Primaries;
use crate::ramp::Ramp;

/// A matrix of 3×3 in rows, as the card takes it.
pub type Matrix = [f64; 9];

/// The corners of sRGB (BT.709), as x, y of the CIE 1931 diagram.
const SRGB: [(f64, f64); 3] = [(0.640, 0.330), (0.300, 0.600), (0.150, 0.060)];

/// Below this, in each entry, the panel is taken for sRGB and nothing is corrected.
const NEGLIGIBLE: f64 = 0.004;

/// The largest value of the magnitude of an entry of the matrix: the card has 31 bits for it.
const MOST: f64 = 2_147_483_647.0;

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut product = [0.0; 9];
    for row in 0..3 {
        for column in 0..3 {
            product[row * 3 + column] = (0..3).map(|k| a[row * 3 + k] * b[k * 3 + column]).sum();
        }
    }
    product
}

fn inverse(m: &Matrix) -> Option<Matrix> {
    let [a, b, c, d, e, f, g, h, i] = *m;
    let cofactors = [
        e * i - f * h,
        c * h - b * i,
        b * f - c * e,
        f * g - d * i,
        a * i - c * g,
        c * d - a * f,
        d * h - e * g,
        b * g - a * h,
        a * e - b * d,
    ];
    let determinant = a * cofactors[0] + b * cofactors[3] + c * cofactors[6];
    if !determinant.is_finite() || determinant.abs() < 1e-9 {
        return None;
    }
    Some(cofactors.map(|cofactor| cofactor / determinant))
}

/// What turns the levels of three primaries into the XYZ of the light they make, when their
/// white is `white`.
fn to_xyz(corners: [(f64, f64); 3], white: (f64, f64)) -> Option<Matrix> {
    let column = |(x, y): (f64, f64)| [x / y, 1.0, (1.0 - x - y) / y];
    let [r, g, b] = corners.map(column);
    let primaries = [r[0], g[0], b[0], r[1], g[1], b[1], r[2], g[2], b[2]];
    let [wx, wy, wz] = column(white);
    let unit = inverse(&primaries)?;
    let scale = [
        unit[0] * wx + unit[1] * wy + unit[2] * wz,
        unit[3] * wx + unit[4] * wy + unit[5] * wz,
        unit[6] * wx + unit[7] * wy + unit[8] * wz,
    ];
    Some([
        r[0] * scale[0],
        g[0] * scale[1],
        b[0] * scale[2],
        r[1] * scale[0],
        g[1] * scale[1],
        b[1] * scale[2],
        r[2] * scale[0],
        g[2] * scale[1],
        b[2] * scale[2],
    ])
}

fn sane((x, y): (f32, f32)) -> Option<(f64, f64)> {
    let inside = x.is_finite() && y.is_finite() && x > 0.0 && y > 0.0 && x + y < 1.0;
    inside.then_some((f64::from(x), f64::from(y)))
}

/// The matrix that takes linear sRGB to the linear light of the panel, with the white of the
/// panel kept (so each row adds to one and white stays white). `None` if the panel says
/// something that cannot be, or if it is sRGB already so there is nothing to correct.
pub fn matrix(panel: &Primaries) -> Option<Matrix> {
    let corners = [panel.red, panel.green, panel.blue].map(sane);
    let [Some(red), Some(green), Some(blue)] = corners else {
        return None;
    };
    let white = sane(panel.white)?;
    let own = to_xyz([red, green, blue], white)?;
    let srgb = to_xyz(SRGB, white)?;
    let m = multiply(&inverse(&own)?, &srgb);
    let reasonable = m.iter().all(|entry| entry.is_finite() && entry.abs() < 4.0);
    let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let changes = m
        .iter()
        .zip(identity)
        .any(|(a, b)| (a - b).abs() > NEGLIGIBLE);
    (reasonable && changes).then_some(m)
}

/// An entry of the matrix as the card wants it: sign and magnitude, 31.32 bits.
pub fn word(value: f64) -> u64 {
    let magnitude = (value.abs().min(MOST) * 4_294_967_296.0).round() as u64;
    if value < 0.0 {
        magnitude | (1 << 63)
    } else {
        magnitude
    }
}

/// The matrix as the property `CTM` takes it.
pub fn words(m: &Matrix) -> [u64; 9] {
    m.map(word)
}

fn decode(encoded: f64) -> f64 {
    if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

fn encode(linear: f64) -> f64 {
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// The table that makes levels linear (the sRGB curve), of `size` entries.
pub fn decoding(size: usize) -> Option<Vec<u16>> {
    if !(2..=crate::MAX_RAMP).contains(&size) {
        return None;
    }
    let last = (size - 1) as f64;
    Some(
        (0..size)
            .map(|level| (decode(level as f64 / last) * 65535.0).round() as u16)
            .collect(),
    )
}

/// The table of gamma for a card that has the matrix in front of it: `ramp` (what the night
/// light and the profile want) seen from linear light, so the levels are encoded again.
pub fn after_matrix(ramp: &Ramp) -> Ramp {
    let through = |channel: &[u16]| -> Vec<u16> {
        let last = channel.len().saturating_sub(1);
        (0..channel.len())
            .map(|level| {
                let at = encode(level as f64 / last.max(1) as f64) * last as f64;
                let low = (at.floor() as usize).min(last);
                let high = (low + 1).min(last);
                let share = at - low as f64;
                let (a, b) = (f64::from(channel[low]), f64::from(channel[high]));
                a.mul_add(1.0 - share, b * share).round() as u16
            })
            .collect()
    };
    Ramp {
        red: through(&ramp.red),
        green: through(&ramp.green),
        blue: through(&ramp.blue),
    }
}

#[cfg(test)]
mod tests;
