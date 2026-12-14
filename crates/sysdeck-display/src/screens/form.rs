//! The form of one monitor.

use rust_i18n::t;
use sysdeck_monitors::{ROTATIONS, Side};
use sysdeck_panel::{OptionForm, OptionRow};

use super::{
    model::{Screen, Settings},
    own::factor,
};

#[derive(Clone, Copy, PartialEq)]
enum Row {
    On,
    Size,
    Rate,
    Scale,
    Rotation,
    Side,
}

/// What can be asked of a monitor, in the order it is shown.
const ROWS: [Row; 6] = [
    Row::On,
    Row::Size,
    Row::Rate,
    Row::Scale,
    Row::Rotation,
    Row::Side,
];

fn scales(screen: &Screen) -> Vec<f64> {
    let mut scales: Vec<f64> = sysdeck_monitors::SCALES.into_iter().map(factor).collect();
    if let Some(now) = screen.now.scale
        && !scales.contains(&now)
    {
        scales.push(now);
        scales.sort_by(f64::total_cmp);
    }
    scales
}

/// The first choice of size, rate, scale and side is to let the compositor decide.
fn with_automatic<T>(items: &[T], label: impl Fn(&T) -> String) -> Vec<String> {
    let automatic = t!("automatic").into_owned();
    std::iter::once(automatic)
        .chain(items.iter().map(label))
        .collect()
}

/// The sizes the monitor has, once each, as it lists them.
fn sizes(screen: &Screen) -> Vec<(u16, u16)> {
    let mut sizes: Vec<(u16, u16)> = Vec::new();
    for mode in &screen.modes {
        let size = (mode.width, mode.height);
        if !sizes.contains(&size) {
            sizes.push(size);
        }
    }
    sizes
}

/// The rates the monitor has, once each, the highest first.
fn rates(screen: &Screen) -> Vec<u32> {
    let mut rates: Vec<u32> = screen.modes.iter().map(|mode| mode.refresh).collect();
    rates.sort_unstable_by(|a, b| b.cmp(a));
    rates.dedup();
    rates
}

fn rate_label(rate: &u32) -> String {
    format!("{:.2} Hz", f64::from(*rate) / 1000.0)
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
        Side::Same => t!("side_same"),
    }
    .into_owned()
}

fn field(row: Row, screen: &Screen) -> OptionRow {
    let now = screen.now;
    match row {
        Row::On => OptionRow::toggle(t!("row_on"), now.on),
        Row::Size => {
            let sizes = sizes(screen);
            OptionRow::choice(
                t!("row_mode"),
                with_automatic(&sizes, |(w, h)| format!("{w}x{h}")),
                at(&sizes, now.size),
            )
        }
        Row::Rate => {
            let rates = rates(screen);
            OptionRow::choice(
                t!("row_rate"),
                with_automatic(&rates, rate_label),
                at(&rates, now.rate),
            )
        }
        Row::Scale => {
            let scales = scales(screen);
            OptionRow::choice(
                t!("row_scale"),
                with_automatic(&scales, |s| format!("{s}")),
                at(&scales, now.scale),
            )
        }
        Row::Rotation => OptionRow::choice(
            t!("row_rotation"),
            with_automatic(&ROTATIONS, |degrees| format!("{degrees}°")),
            at(&ROTATIONS, now.rotation),
        ),
        Row::Side => OptionRow::choice(
            t!("row_side"),
            with_automatic(&Side::ALL, side_label),
            at(&Side::ALL, now.side),
        ),
    }
}

pub fn open(screen: &Screen) -> OptionForm {
    let fields = ROWS.iter().map(|row| field(*row, screen)).collect();
    OptionForm::new(t!("monitor_title", name = screen.name), fields)
}

/// What the form asks for. `Err` has the row to blame and why; nothing in it can be wrong
/// yet, as every row is a choice.
pub fn read(form: &OptionForm, screen: &Screen) -> Result<Settings, (usize, String)> {
    let place = |row: Row| ROWS.iter().position(|r| *r == row);
    // The choice after "automatic", of a row.
    let chosen = |row: Row| place(row).and_then(|at| form.chosen(at).checked_sub(1));
    let scales = scales(screen);
    Ok(Settings {
        on: place(Row::On).is_some_and(|at| form.toggled(at)),
        size: chosen(Row::Size).and_then(|at| sizes(screen).get(at).copied()),
        rate: chosen(Row::Rate).and_then(|at| rates(screen).get(at).copied()),
        scale: chosen(Row::Scale).and_then(|at| scales.get(at).copied()),
        side: chosen(Row::Side).and_then(|at| Side::ALL.get(at).copied()),
        rotation: chosen(Row::Rotation).and_then(|at| ROTATIONS.get(at).copied()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::{model::Mode, testing::desk_screen};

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
    fn what_is_chosen_comes_back_as_it_was_set() {
        let mut screen = desk_screen();
        screen.now = Settings {
            size: Some((2560, 1440)),
            rate: Some(143_912),
            scale: Some(1.25),
            side: Some(Side::Above),
            rotation: Some(270),
            ..screen.now
        };
        assert_eq!(read(&open(&screen), &screen), Ok(screen.now));
        assert_eq!(ROWS.len(), 6);
        assert_eq!(scales(&screen), [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0]);
        screen.now.side = None;
        assert_eq!(read(&open(&screen), &screen), Ok(screen.now));
    }

    #[test]
    fn the_sizes_and_the_rates_are_listed_once_each() {
        let mut screen = desk_screen();
        let mode = |width, height, hertz: u32| Mode {
            width,
            height,
            refresh: hertz * 1000,
        };
        screen.modes = vec![
            mode(1920, 1080, 60),
            mode(1920, 1080, 144),
            mode(2560, 1440, 60),
        ];
        assert_eq!(sizes(&screen), [(1920, 1080), (2560, 1440)]);
        assert_eq!(rates(&screen), [144_000, 60_000]);
        assert_eq!(rate_label(&59_940), "59.94 Hz");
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
            "side_same",
        ];
        assert_eq!(words, keys.map(|key| t!(key).into_owned()));
        assert!(words.iter().all(|word| !word.is_empty()));
    }
}
