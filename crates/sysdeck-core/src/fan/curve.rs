//! A curve: how fast a fan goes at each temperature, between points joined by straight lines.
//!
//! The rules of [`super`] still hold: a speed is 25 to 100 percent, and the machine being hot
//! takes the fans back. A curve only has to be sensible: temperatures go up, and so do speeds,
//! so a hotter machine never gets a slower fan.

use super::MIN_PERCENT;

/// Fewest and most points of a curve.
pub const MIN_POINTS: usize = 2;
pub const MAX_POINTS: usize = 8;
/// The temperatures a point may have, in degrees.
pub const COLDEST: f64 = 20.0;
pub const HOTTEST: f64 = 100.0;
/// How far the speed has to fall before the fan is slowed: a fan that follows every wobble of the
/// temperature is more annoying than one that is a little too fast. Going faster is never held back.
pub const SLOWDOWN: u8 = 5;

/// A point of a curve: at this temperature, this speed in percent.
pub type Point = (f64, u8);

#[derive(Debug, Clone, PartialEq)]
pub struct Curve(Vec<Point>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Fewer than two points, or more than eight.
    Points,
    /// A temperature out of range, or one that does not rise from the one before.
    Temperatures,
    /// A speed out of range, or one that falls from the one before.
    Speeds,
}

impl Curve {
    pub fn new(points: Vec<Point>) -> Result<Self, Problem> {
        if !(MIN_POINTS..=MAX_POINTS).contains(&points.len()) {
            return Err(Problem::Points);
        }
        let temperatures_ok = points
            .iter()
            .all(|(t, _)| t.is_finite() && (COLDEST..=HOTTEST).contains(t))
            && points
                .iter()
                .zip(points.iter().skip(1))
                .all(|(a, b)| a.0 < b.0);
        if !temperatures_ok {
            return Err(Problem::Temperatures);
        }
        let speeds_ok = points.iter().all(|(_, p)| (MIN_PERCENT..=100).contains(p))
            && points
                .iter()
                .zip(points.iter().skip(1))
                .all(|(a, b)| a.1 <= b.1);
        if !speeds_ok {
            return Err(Problem::Speeds);
        }
        Ok(Self(points))
    }

    /// The speed at `temperature`: the first speed below the first point, the last above the
    /// last, and a straight line between two points.
    pub fn percent_at(&self, temperature: f64) -> u8 {
        let points = &self.0;
        // A curve has two points at least; with none, a fan runs at full speed.
        let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) else {
            return 100;
        };
        if temperature <= first.0 {
            return first.1;
        }
        if temperature >= last.0 {
            return last.1;
        }
        let mut pairs = points.iter().zip(points.iter().skip(1));
        let between = pairs
            .clone()
            .find(|(_, after)| temperature <= after.0)
            .or_else(|| pairs.next_back());
        let Some((&(t0, p0), &(t1, p1))) = between else {
            return last.1;
        };
        let share = (temperature - t0) / (t1 - t0);
        let percent = f64::from(p0) + share * (f64::from(p1) - f64::from(p0));
        u8::try_from(percent.round() as i64)
            .unwrap_or(p1)
            .clamp(MIN_PERCENT, 100)
    }
}

/// The curves that come with sysdeck, by name.
pub fn preset(name: &str) -> Option<Curve> {
    let points = match name {
        "quiet" => vec![(40.0, 25), (60.0, 35), (70.0, 55), (80.0, 80), (84.0, 100)],
        "balanced" => vec![(40.0, 30), (55.0, 45), (65.0, 65), (75.0, 85), (82.0, 100)],
        "performance" => vec![(35.0, 40), (50.0, 60), (60.0, 80), (70.0, 100)],
        _ => return None,
    };
    Curve::new(points).ok()
}

/// The names of [`preset`], in the order they are offered.
pub const PRESETS: [&str; 3] = ["quiet", "balanced", "performance"];

/// Decides when a new speed is worth asking for: faster at once, slower only when it is
/// [`SLOWDOWN`] less than what the fan is held at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Follower {
    held: Option<u8>,
}

impl Follower {
    /// The speed to ask for, if there is one to ask for now.
    pub fn next(&mut self, curve: &Curve, temperature: f64) -> Option<u8> {
        let wanted = curve.percent_at(temperature);
        let ask = match self.held {
            None => true,
            Some(held) => wanted > held || held.saturating_sub(wanted) >= SLOWDOWN,
        };
        ask.then(|| {
            self.held = Some(wanted);
            wanted
        })
    }

    /// The fan was given back or the request failed: the next reading asks again.
    pub fn forget(&mut self) {
        self.held = None;
    }
}

#[cfg(test)]
mod tests;
