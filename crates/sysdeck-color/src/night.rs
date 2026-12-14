//! The night light: the temperature the screen has at each minute of the day.

use crate::temperature::{Kelvin, NEUTRAL};

pub const MINUTES_PER_DAY: u16 = 24 * 60;

/// The minute of the day at `hour` and `minute` of the clock; what is past the clock is its
/// last minute.
pub fn minute_of_day(hour: u8, minute: u8) -> u16 {
    let (hour, minute) = (u16::from(hour.min(23)), u16::from(minute.min(59)));
    hour * 60 + minute
}

/// Warm in the evening and the night, neutral in the day, with a slow change between them
/// rather than a jump. Times are minutes since midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NightLight {
    pub enabled: bool,
    pub day: Kelvin,
    pub night: Kelvin,
    /// When the evening starts to get warm, and when the morning is done being.
    pub from: u16,
    pub to: u16,
    /// Minutes that the change takes at each end.
    pub transition: u16,
}

impl Default for NightLight {
    fn default() -> Self {
        Self {
            enabled: false,
            day: NEUTRAL,
            night: Kelvin::new(4000),
            from: 22 * 60,
            to: 6 * 60,
            transition: 60,
        }
    }
}

impl NightLight {
    /// The temperature at `minute` of the day; a minute past the day counts from the start of
    /// the next. With the night light off it is always the day's.
    pub fn at(&self, minute: u16) -> Kelvin {
        if !self.enabled {
            return self.day;
        }
        let progress = self.progress(minute % MINUTES_PER_DAY);
        let (day, night) = (f32::from(self.day.get()), f32::from(self.night.get()));
        Kelvin::new((day + (night - day) * progress).round() as u16)
    }

    /// How far into the night it is: 0 in the day, 1 in the middle of the night.
    fn progress(&self, minute: u16) -> f32 {
        let (from, to) = (self.from % MINUTES_PER_DAY, self.to % MINUTES_PER_DAY);
        let night = (to + MINUTES_PER_DAY - from) % MINUTES_PER_DAY;
        if night == 0 {
            return 0.0;
        }
        // The change cannot take longer than the night, or it would not reach the end of it.
        let change = f32::from(self.transition.min(night / 2).max(1));
        let since = |at: u16| f32::from((minute + MINUTES_PER_DAY - at) % MINUTES_PER_DAY);
        let into_night = since(from);
        let left = f32::from(night) - into_night;
        // Past the end of the night, `left` is below zero and so is the day.
        (into_night / change).min(left / change).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on() -> NightLight {
        NightLight {
            enabled: true,
            ..NightLight::default()
        }
    }

    const fn hour(h: u16) -> u16 {
        h * 60
    }

    #[test]
    fn it_does_nothing_when_it_is_off() {
        for minute in [0, hour(3), hour(12), hour(23)] {
            assert_eq!(NightLight::default().at(minute), NEUTRAL);
        }
    }

    #[test]
    fn the_clock_is_counted_in_minutes_and_cannot_pass_the_day() {
        assert_eq!(minute_of_day(0, 0), 0);
        assert_eq!(minute_of_day(6, 30), 390);
        assert_eq!(minute_of_day(23, 59), MINUTES_PER_DAY - 1);
        assert_eq!(minute_of_day(u8::MAX, u8::MAX), MINUTES_PER_DAY - 1);
    }

    #[test]
    fn the_day_is_neutral_and_the_middle_of_the_night_is_warm() {
        let light = on();
        assert_eq!(light.at(hour(12)), light.day);
        assert_eq!(light.at(hour(2)), light.night);
        assert_eq!(light.at(hour(23) + 30), light.night);
    }

    #[test]
    fn the_change_is_gradual_at_both_ends_and_goes_one_way() {
        let light = on();
        let evening: Vec<u16> = (0..=60)
            .step_by(10)
            .map(|m| light.at(hour(22) + m).get())
            .collect();
        assert_eq!(evening[0], light.day.get());
        assert_eq!(*evening.last().unwrap(), light.night.get());
        assert!(evening.windows(2).all(|p| p[1] <= p[0]), "{evening:?}");
        let morning: Vec<u16> = (0..=60)
            .step_by(10)
            .map(|m| light.at(hour(5) + m).get())
            .collect();
        assert_eq!(morning[0], light.night.get());
        assert_eq!(*morning.last().unwrap(), light.day.get());
        assert!(morning.windows(2).all(|p| p[1] >= p[0]), "{morning:?}");
    }

    #[test]
    fn half_way_through_the_change_it_is_half_way_between() {
        let light = on();
        // 6500 K by day, 4000 K at night: 5250 K is the middle.
        assert_eq!(light.at(hour(22) + 30).get(), 5250);
        assert_eq!(light.at(hour(5) + 30).get(), 5250);
        assert_eq!(light.at(hour(22) + 15).get(), 5875);
    }

    #[test]
    fn the_times_of_any_day_and_any_value_are_taken() {
        let next_day = NightLight {
            from: MINUTES_PER_DAY + 22 * 60,
            to: MINUTES_PER_DAY + 6 * 60,
            ..on()
        };
        for minute in [0, hour(5) + 30, hour(12), hour(22) + 30, hour(23)] {
            assert_eq!(next_day.at(minute), on().at(minute), "{minute}");
        }
        let wild = NightLight {
            from: u16::MAX,
            to: u16::MAX - 1,
            transition: u16::MAX,
            ..on()
        };
        for minute in (0..=u16::MAX).step_by(13) {
            wild.at(minute);
        }
    }

    #[test]
    fn a_night_that_does_not_cross_midnight_works_too() {
        let light = NightLight {
            from: hour(13),
            to: hour(17),
            transition: 30,
            ..on()
        };
        assert_eq!(light.at(hour(12)), light.day);
        assert_eq!(light.at(hour(15)), light.night);
        assert_eq!(light.at(hour(18)), light.day);
    }

    #[test]
    fn a_change_longer_than_the_night_is_cut_to_fit_it() {
        let light = NightLight {
            from: hour(1),
            to: hour(2),
            transition: 600,
            ..on()
        };
        assert_eq!(light.at(hour(1) + 30), light.night);
        assert_eq!(light.at(hour(3)), light.day);
        // Half the night to get warm and half to get cool: a quarter in, half way.
        assert_eq!(light.at(hour(1) + 15).get(), 5250);
    }

    #[test]
    fn a_night_with_no_length_is_all_day_and_no_minute_breaks_it() {
        let light = NightLight {
            from: hour(5),
            to: hour(5),
            ..on()
        };
        assert_eq!(light.at(hour(5)), light.day);
        for minute in (0..=u16::MAX).step_by(7) {
            let found = on().at(minute).get();
            assert!((on().night.get()..=on().day.get()).contains(&found));
        }
    }
}
