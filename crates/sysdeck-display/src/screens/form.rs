//! The form of one monitor.

use rust_i18n::t;
use sysdeck_monitors::Side;
use sysdeck_panel::{OptionForm, OptionRow};

use super::{
    model::{Kind, Mode, SCALES, Screen, Settings, Transform},
    own::factor,
};

#[derive(Clone, Copy, PartialEq)]
enum Row {
    On,
    Mode,
    Scale,
    Rotation,
    Position,
    Side,
}

/// What each compositor lets be asked, in the order it is shown.
fn rows(kind: Kind) -> &'static [Row] {
    match kind {
        Kind::Niri => &[Row::On, Row::Mode, Row::Scale, Row::Rotation, Row::Position],
        Kind::SysdeckWm => &[Row::On, Row::Mode, Row::Scale, Row::Side],
    }
}

/// `-32768,-32768`
const MAX_POSITION: usize = 13;
/// Farther than any desk.
const FARTHEST: i32 = 32_767;

fn scales(screen: &Screen) -> Vec<f64> {
    let mut scales = match screen.kind {
        Kind::Niri => SCALES.to_vec(),
        Kind::SysdeckWm => sysdeck_monitors::SCALES.into_iter().map(factor).collect(),
    };
    if let Some(now) = screen.now.scale
        && !scales.contains(&now)
    {
        scales.push(now);
        scales.sort_by(f64::total_cmp);
    }
    scales
}

/// The first choice of mode, scale and side is to let the compositor decide.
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

pub fn side_label(side: &Side) -> String {
    match side {
        Side::Left => t!("side_left"),
        Side::Right => t!("side_right"),
        Side::Above => t!("side_above"),
        Side::Below => t!("side_below"),
    }
    .into_owned()
}

fn field(row: Row, screen: &Screen) -> OptionRow {
    let now = screen.now;
    match row {
        Row::On => OptionRow::toggle(t!("row_on"), now.on),
        Row::Mode => OptionRow::choice(
            t!("row_mode"),
            with_automatic(&screen.modes, |m: &Mode| m.label()),
            at(&screen.modes, now.mode),
        ),
        Row::Scale => {
            let scales = scales(screen);
            OptionRow::choice(
                t!("row_scale"),
                with_automatic(&scales, |s| format!("{s}")),
                at(&scales, now.scale),
            )
        }
        Row::Rotation => {
            let rotations = Transform::ALL.map(|r| r.config().to_owned()).to_vec();
            OptionRow::choice(t!("row_rotation"), rotations, now.transform as usize)
        }
        Row::Position => OptionRow::text(
            t!("row_position"),
            now.position
                .map_or(String::new(), |(x, y)| format!("{x},{y}")),
            |c| c.is_ascii_digit() || "-, ".contains(c),
            MAX_POSITION,
            t!("automatic"),
        ),
        Row::Side => OptionRow::choice(
            t!("row_side"),
            with_automatic(&Side::ALL, side_label),
            at(&Side::ALL, now.side),
        ),
    }
}

pub fn open(screen: &Screen) -> OptionForm {
    let fields = rows(screen.kind)
        .iter()
        .map(|row| field(*row, screen))
        .collect();
    OptionForm::new(t!("monitor_title", name = screen.name), fields)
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
    let place = |row: Row| rows(screen.kind).iter().position(|r| *r == row);
    // The choice after "automatic", of a row this compositor has.
    let chosen = |row: Row| place(row).and_then(|at| form.chosen(at).checked_sub(1));
    let scales = scales(screen);
    let rotation = place(Row::Rotation).map_or(0, |at| form.chosen(at));
    let typed = match place(Row::Position) {
        Some(at) => position(form.typed(at)).map_err(|()| (at, t!("bad_position").into_owned()))?,
        None => None,
    };
    Ok(Settings {
        on: place(Row::On).is_some_and(|at| form.toggled(at)),
        mode: chosen(Row::Mode).and_then(|at| screen.modes.get(at).copied()),
        scale: chosen(Row::Scale).and_then(|at| scales.get(at).copied()),
        transform: Transform::ALL[rotation.min(Transform::ALL.len() - 1)],
        position: typed,
        side: chosen(Row::Side).and_then(|at| Side::ALL.get(at).copied()),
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
    fn sysdeck_wm_is_asked_for_a_side_and_not_for_what_it_cannot_do() {
        let mut screen = desk_screen();
        screen.kind = Kind::SysdeckWm;
        screen.now = Settings {
            scale: Some(1.25),
            position: None,
            side: Some(Side::Above),
            ..screen.now
        };
        assert_eq!(read(&open(&screen), &screen), Ok(screen.now));
        assert_eq!(rows(screen.kind).len(), 4);
        assert_eq!(scales(&screen), [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0]);
        screen.now.side = None;
        assert_eq!(read(&open(&screen), &screen), Ok(screen.now));
    }

    #[test]
    fn each_side_has_its_own_words_after_automatic() {
        let words = with_automatic(&Side::ALL, side_label);
        let keys = [
            "automatic",
            "side_left",
            "side_right",
            "side_above",
            "side_below",
        ];
        assert_eq!(words, keys.map(|key| t!(key).into_owned()));
        assert!(words.iter().all(|word| !word.is_empty()));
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
