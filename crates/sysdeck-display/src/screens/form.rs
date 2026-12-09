//! The form of one monitor.

use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionRow};

use super::model::{Mode, SCALES, Screen, Settings, Transform};

const ON: usize = 0;
const MODE: usize = 1;
const SCALE: usize = 2;
const ROTATION: usize = 3;
const POSITION: usize = 4;
/// `-32768,-32768`
const MAX_POSITION: usize = 13;
/// Farther than any desk.
const FARTHEST: i32 = 32_767;

fn scales(screen: &Screen) -> Vec<f64> {
    let mut scales = SCALES.to_vec();
    if let Some(now) = screen.now.scale
        && !scales.contains(&now)
    {
        scales.push(now);
        scales.sort_by(f64::total_cmp);
    }
    scales
}

/// The first choice of mode and scale is to let niri decide.
fn with_automatic<T>(items: &[T], label: impl Fn(&T) -> String) -> Vec<String> {
    let automatic = t!("automatic").into_owned();
    std::iter::once(automatic)
        .chain(items.iter().map(label))
        .collect()
}

fn at<T: PartialEq>(items: &[T], now: Option<T>) -> usize {
    now.and_then(|now| items.iter().position(|i| *i == now))
        .map_or(0, |at| at + 1)
}

pub fn open(screen: &Screen) -> OptionForm {
    let now = screen.now;
    let scales = scales(screen);
    let rotations = Transform::ALL.map(|r| r.config().to_owned()).to_vec();
    let position = now
        .position
        .map_or(String::new(), |(x, y)| format!("{x},{y}"));
    let rows = vec![
        OptionRow::toggle(t!("row_on"), now.on),
        OptionRow::choice(
            t!("row_mode"),
            with_automatic(&screen.modes, |m: &Mode| m.label()),
            at(&screen.modes, now.mode),
        ),
        OptionRow::choice(
            t!("row_scale"),
            with_automatic(&scales, |s| format!("{s}")),
            at(&scales, now.scale),
        ),
        OptionRow::choice(t!("row_rotation"), rotations, now.transform as usize),
        OptionRow::text(
            t!("row_position"),
            position,
            |c| c.is_ascii_digit() || "-, ".contains(c),
            MAX_POSITION,
            t!("automatic"),
        ),
    ];
    OptionForm::new(t!("monitor_title", name = screen.name), rows)
}

/// `x,y`, or nothing to let niri place it.
fn position(typed: &str) -> Result<Option<(i32, i32)>, ()> {
    if typed.trim().is_empty() {
        return Ok(None);
    }
    let (x, y) = typed.split_once(',').ok_or(())?;
    let number = |text: &str| {
        let value: i32 = text.trim().parse().map_err(|_| ())?;
        (-FARTHEST..=FARTHEST)
            .contains(&value)
            .then_some(value)
            .ok_or(())
    };
    Ok(Some((number(x)?, number(y)?)))
}

/// What the form asks for. `Err` has the row to blame and why.
pub fn read(form: &OptionForm, screen: &Screen) -> Result<Settings, (usize, String)> {
    let chosen = |row: usize| form.chosen(row).checked_sub(1);
    let scales = scales(screen);
    Ok(Settings {
        on: form.toggled(ON),
        mode: chosen(MODE).and_then(|at| screen.modes.get(at).copied()),
        scale: chosen(SCALE).and_then(|at| scales.get(at).copied()),
        transform: Transform::ALL[form.chosen(ROTATION).min(Transform::ALL.len() - 1)],
        position: position(form.typed(POSITION))
            .map_err(|()| (POSITION, t!("bad_position").into_owned()))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::testing::desk_screen;

    #[test]
    fn an_untouched_form_asks_for_what_there_is() {
        let screen = desk_screen();
        assert_eq!(read(&open(&screen), &screen), Ok(screen.now));
    }

    #[test]
    fn a_scale_of_its_own_is_offered() {
        let mut screen = desk_screen();
        screen.now.scale = Some(1.1);
        assert_eq!(read(&open(&screen), &screen), Ok(screen.now));
    }

    #[test]
    fn a_position_is_two_numbers_or_nothing() {
        assert_eq!(position(""), Ok(None));
        assert_eq!(position("2560, -10"), Ok(Some((2560, -10))));
        for bad in ["1", "a,b", "99999,0", "1,2,3"] {
            assert_eq!(position(bad), Err(()), "{bad}");
        }
    }
}
