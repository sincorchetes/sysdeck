//! Which of the modes of a monitor to drive it at.

use crate::Mode;

/// The size wanted if the monitor has it, or else the one it prefers; at the rate wanted if it
/// has that rate at that size, or else the highest it has there.
pub fn pick(
    offered: &[Mode],
    preferred: Option<Mode>,
    size: Option<(u16, u16)>,
    rate: Option<u32>,
) -> Option<Mode> {
    let sized = |mode: &Mode| (mode.width, mode.height);
    let size = size
        .filter(|size| offered.iter().any(|mode| sized(mode) == *size))
        .or_else(|| preferred.as_ref().map(sized))
        .or_else(|| offered.first().map(sized))?;
    let there = || {
        offered
            .iter()
            .filter(move |mode| sized(mode) == size)
            .copied()
    };
    rate.and_then(|rate| there().find(|mode| mode.refresh == rate))
        .or_else(|| there().max_by_key(|mode| mode.refresh))
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn mode(width: u16, height: u16, hertz: u32) -> Mode {
        Mode {
            width,
            height,
            refresh: hertz * 1000,
        }
    }

    const MODES: [Mode; 5] = [
        mode(1920, 1080, 60),
        mode(1920, 1080, 144),
        mode(1920, 1080, 120),
        mode(2560, 1440, 60),
        mode(1280, 720, 75),
    ];

    #[test]
    fn with_nothing_said_it_is_the_size_it_prefers_at_its_highest_rate() {
        let preferred = Some(mode(1920, 1080, 60));
        assert_eq!(
            pick(&MODES, preferred, None, None),
            Some(mode(1920, 1080, 144))
        );
        let other = Some(mode(2560, 1440, 60));
        assert_eq!(pick(&MODES, other, None, None), Some(mode(2560, 1440, 60)));
    }

    #[test]
    fn a_size_and_a_rate_are_taken_if_there_and_otherwise_the_best_that_is() {
        let preferred = Some(mode(1920, 1080, 60));
        let pick = |size, rate| pick(&MODES, preferred, size, rate);
        assert_eq!(
            pick(Some((1920, 1080)), Some(120_000)),
            Some(mode(1920, 1080, 120))
        );
        assert_eq!(
            pick(Some((1920, 1080)), Some(100_000)),
            Some(mode(1920, 1080, 144))
        );
        assert_eq!(
            pick(Some((1280, 720)), Some(144_000)),
            Some(mode(1280, 720, 75))
        );
        assert_eq!(pick(None, Some(120_000)), Some(mode(1920, 1080, 120)));
        // A size the monitor does not have is not an order.
        assert_eq!(pick(Some((800, 600)), None), Some(mode(1920, 1080, 144)));
    }

    #[test]
    fn with_no_preference_the_first_size_is_the_one() {
        assert_eq!(pick(&MODES, None, None, None), Some(mode(1920, 1080, 144)));
        assert_eq!(pick(&[], None, None, None), None);
    }
}
