//! A whole number in the bases that a programmer reads: hexadecimal, binary and octal.

/// The most that an `f64` holds as a whole number with no loss: 2^53.
const EXACT: f64 = 9_007_199_254_740_992.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Radix {
    pub hex: String,
    pub bin: String,
    pub oct: String,
}

/// The number in the three bases, with the sign in front of the prefix, if it is a whole number
/// that an `f64` holds exactly: no fraction, and no more than 2^53 in size.
pub fn radix(value: f64) -> Option<Radix> {
    if !value.is_finite() || value.fract() != 0.0 || value.abs() > EXACT {
        return None;
    }
    // A whole number of at most 2^53 fits, and the cast says it was checked.
    let magnitude = value.abs() as u64;
    let sign = if value < 0.0 { "-" } else { "" };
    Some(Radix {
        hex: format!("{sign}0x{magnitude:X}"),
        bin: format!("{sign}0b{magnitude:b}"),
        oct: format!("{sign}0o{magnitude:o}"),
    })
}

#[cfg(test)]
mod tests;
