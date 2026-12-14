//! The table of gamma that a monitor is given: what each of its levels is shown as.

use crate::icc::Curve;

/// The most entries of a table: the graphics cards ask for 256 to 4096.
pub const MAX_RAMP: usize = 4096;

/// A level of the table is a value of 16 bits for each of red, green and blue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ramp {
    pub red: Vec<u16>,
    pub green: Vec<u16>,
    pub blue: Vec<u16>,
}

impl Ramp {
    /// A table of `size` entries (2 to [`MAX_RAMP`]): the curve of a profile, if there is one,
    /// with each channel then multiplied by what the night light takes from it. `None` for a
    /// size the cards do not have.
    pub fn new(size: usize, curve: Option<&Curve>, multipliers: [f32; 3]) -> Option<Self> {
        if !(2..=MAX_RAMP).contains(&size) {
            return None;
        }
        let channel = |at: usize| -> Vec<u16> {
            (0..size)
                .map(|level| {
                    let x = level as f32 / (size - 1) as f32;
                    let seen = curve.map_or(x, |curve| curve.sample(at, x));
                    (seen * multipliers[at])
                        .clamp(0.0, 1.0)
                        .mul_add(65535.0, 0.5) as u16
                })
                .collect()
        };
        Some(Self {
            red: channel(0),
            green: channel(1),
            blue: channel(2),
        })
    }

    pub fn len(&self) -> usize {
        self.red.len()
    }

    pub fn is_empty(&self) -> bool {
        self.red.is_empty()
    }

    /// Whether it changes nothing: each level is shown as itself.
    pub fn is_identity(&self) -> bool {
        let size = self.len();
        [&self.red, &self.green, &self.blue].iter().all(|channel| {
            channel.iter().enumerate().all(|(level, &value)| {
                let exact = level as f32 / (size - 1) as f32 * 65535.0;
                (f32::from(value) - exact).abs() <= 1.0
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_nothing_to_change_it_is_the_identity() {
        for size in [2, 256, 1024, MAX_RAMP] {
            let ramp = Ramp::new(size, None, [1.0; 3]).unwrap();
            assert_eq!(ramp.len(), size);
            assert!(ramp.is_identity(), "{size}");
            assert_eq!((ramp.red[0], ramp.red[size - 1]), (0, u16::MAX));
        }
    }

    #[test]
    fn it_says_whether_it_has_entries() {
        let ramp = Ramp::new(2, None, [1.0; 3]).unwrap();
        assert!(!ramp.is_empty());
        let nothing = Ramp {
            red: Vec::new(),
            green: Vec::new(),
            blue: Vec::new(),
        };
        assert!(nothing.is_empty());
    }

    #[test]
    fn the_sizes_the_cards_do_not_have_are_refused() {
        for size in [0, 1, MAX_RAMP + 1, usize::MAX] {
            assert_eq!(Ramp::new(size, None, [1.0; 3]), None, "{size}");
        }
    }

    #[test]
    fn a_channel_is_multiplied_and_the_black_stays_black() {
        let ramp = Ramp::new(256, None, [1.0, 0.8, 0.5]).unwrap();
        assert!(!ramp.is_identity());
        assert_eq!(
            (ramp.red[255], ramp.green[255], ramp.blue[255]),
            (65535, 52428, 32768)
        );
        assert_eq!((ramp.red[0], ramp.green[0], ramp.blue[0]), (0, 0, 0));
        assert!(ramp.blue.windows(2).all(|pair| pair[1] >= pair[0]));
    }

    #[test]
    fn the_multipliers_cannot_take_it_out_of_range() {
        let ramp = Ramp::new(16, None, [7.0, -3.0, f32::NAN]).unwrap();
        assert_eq!(ramp.red[15], u16::MAX);
        assert_eq!(ramp.green[15], 0);
        assert_eq!(ramp.blue[15], 0);
    }
}
