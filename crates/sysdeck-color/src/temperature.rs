//! The color of a white light, from its temperature, as what each channel is multiplied by.

/// The white the screens are made for: it changes nothing.
pub const NEUTRAL: Kelvin = Kelvin(6500);

const LEAST: u16 = 1000;
const MOST: u16 = 10_000;

/// A temperature of the light, kept between 1000 and 10000 K.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kelvin(u16);

impl Kelvin {
    pub fn new(kelvin: u16) -> Self {
        Self(kelvin.clamp(LEAST, MOST))
    }

    pub fn get(self) -> u16 {
        self.0
    }

    /// What red, green and blue are multiplied by, from 0 to 1: the white of this temperature
    /// seen as the neutral one, so 6500 K changes nothing and the warmer lights only take
    /// away from the other colors.
    pub fn multipliers(self) -> [f32; 3] {
        if self == NEUTRAL {
            return [1.0; 3];
        }
        let (light, neutral) = (white(self.0), white(NEUTRAL.0));
        std::array::from_fn(|at| (light[at] / neutral[at]).clamp(0.0, 1.0) as f32)
    }
}

/// An approximation of the color of a black body, the fit of Tanner Helland, from 0 to 255.
fn white(kelvin: u16) -> [f64; 3] {
    let t = f64::from(kelvin) / 100.0;
    let red = if t <= 66.0 {
        255.0
    } else {
        329.698_727_446 * (t - 60.0).powf(-0.133_204_759_2)
    };
    let green = if t <= 66.0 {
        99.470_802_586_1 * t.ln() - 161.119_568_166_1
    } else {
        288.122_169_528_3 * (t - 60.0).powf(-0.075_514_849_2)
    };
    let blue = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7
    };
    [red, green, blue].map(|channel| channel.clamp(1.0, 255.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_neutral_white_changes_nothing() {
        assert_eq!(NEUTRAL.multipliers(), [1.0; 3]);
    }

    #[test]
    fn a_warmer_light_takes_blue_first_and_never_adds() {
        let [red, green, blue] = Kelvin::new(3400).multipliers();
        assert!(blue < green && green < red, "{red} {green} {blue}");
        assert!(red <= 1.0);
        let [_, _, candle] = Kelvin::new(1000).multipliers();
        assert!(candle < blue);
    }

    #[test]
    fn a_cooler_light_takes_red_away() {
        let [red, _, blue] = Kelvin::new(9000).multipliers();
        assert!(red < 1.0 && blue >= red, "{red} {blue}");
    }

    #[test]
    fn the_temperature_stays_within_its_limits() {
        assert_eq!(Kelvin::new(0).get(), 1000);
        assert_eq!(Kelvin::new(u16::MAX).get(), 10_000);
        for kelvin in (0..=u16::MAX).step_by(250) {
            for channel in Kelvin::new(kelvin).multipliers() {
                assert!((0.0..=1.0).contains(&channel), "{kelvin}: {channel}");
            }
        }
    }

    /// The fit of Tanner Helland, worked out by hand for 4000 K (255, 206, 166 over the white of
    /// 6500 K) and for the other temperatures of each of its branches.
    #[test]
    fn the_multipliers_are_those_of_the_fit() {
        let known: [(u16, [f32; 3]); 7] = [
            (1000, [1.0, 0.2673, 0.0040]),
            (2700, [1.0, 0.6561, 0.3496]),
            (3400, [1.0, 0.7463, 0.5406]),
            (4000, [1.0, 0.8099, 0.6642]),
            (5000, [1.0, 0.8973, 0.8236]),
            (9000, [0.8219, 0.8770, 1.0]),
            (10_000, [0.7910, 0.8582, 1.0]),
        ];
        for (kelvin, expected) in known {
            let found = Kelvin::new(kelvin).multipliers();
            for (found, expected) in found.into_iter().zip(expected) {
                assert!(
                    (found - expected).abs() < 0.001,
                    "{kelvin}: {found} {expected}"
                );
            }
        }
    }

    #[test]
    fn it_gets_warmer_as_the_temperature_goes_down() {
        let blues: Vec<f32> = [6000, 5000, 4000, 3000, 2000]
            .map(|k| Kelvin::new(k).multipliers()[2])
            .to_vec();
        assert!(blues.windows(2).all(|pair| pair[1] < pair[0]), "{blues:?}");
    }
}
