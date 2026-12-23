//! A result as text: twelve significant digits, so that `0.1 + 0.2` shows `0.3`.

/// How many significant digits are shown; `f64` holds 15 to 17, and the last ones are noise.
pub const SIGNIFICANT_DIGITS: usize = 12;

/// What separates the decimals, by the language of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DecimalMark {
    #[default]
    Dot,
    Comma,
}

impl DecimalMark {
    fn as_str(self) -> &'static str {
        match self {
            Self::Dot => ".",
            Self::Comma => ",",
        }
    }
}

/// Plain digits for magnitudes from 1e-5 to 1e15, scientific (`1.5e20`) beyond. A negative zero
/// and anything that rounds to zero show as `0`. `None` for what is not a finite number.
pub fn display(value: f64, mark: DecimalMark) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let scientific = format!("{:.*e}", SIGNIFICANT_DIGITS - 1, value.abs());
    let (mantissa, exponent) = scientific.split_once('e')?;
    let exponent: i32 = exponent.parse().ok()?;
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    if digits.is_empty() {
        return Some("0".to_owned());
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let body = if (-5..15).contains(&exponent) {
        plain(digits, exponent, mark.as_str())
    } else {
        scientific_text(digits, exponent, mark.as_str())
    };
    Some(format!("{sign}{body}"))
}

/// `digits` are the significant digits without trailing zeros; the first is worth `10^exponent`.
fn plain(digits: &str, exponent: i32, mark: &str) -> String {
    let integer_digits = exponent + 1;
    if integer_digits <= 0 {
        let zeros = "0".repeat(integer_digits.unsigned_abs() as usize);
        return format!("0{mark}{zeros}{digits}");
    }
    let integer_digits = integer_digits as usize;
    if integer_digits >= digits.len() {
        let zeros = "0".repeat(integer_digits - digits.len());
        return format!("{digits}{zeros}");
    }
    let (whole, fraction) = digits.split_at(integer_digits);
    format!("{whole}{mark}{fraction}")
}

fn scientific_text(digits: &str, exponent: i32, mark: &str) -> String {
    let (first, rest) = digits.split_at(1);
    let fraction = if rest.is_empty() {
        String::new()
    } else {
        format!("{mark}{rest}")
    };
    format!("{first}{fraction}e{exponent}")
}

#[cfg(test)]
mod tests;
