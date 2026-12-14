//! The form of the color: the night light and the ICC profile of each monitor.

use std::path::Path;

use rust_i18n::t;
use sysdeck_color::{
    Kelvin, MAX_PROFILE_BYTES, MAX_PROFILES, NightLight, Profile, Wish, format_clock, parse_clock,
    read_bounded, vcgt,
};
use sysdeck_panel::{OptionForm, OptionRow};

/// What the temperatures and the change may be, besides what the file says.
const DAYS: [u16; 4] = [6500, 6000, 5500, 5000];
const WARMS: [u16; 8] = [5000, 4500, 4000, 3500, 3000, 2500, 2000, 1500];
const CHANGES: [u16; 6] = [15, 30, 60, 90, 120, 180];

const NIGHT: usize = 0;
const DAY: usize = 1;
const WARM: usize = 2;
const FROM: usize = 3;
const TO: usize = 4;
const CHANGE: usize = 5;
/// The rows before those of the monitors.
const FIXED_ROWS: usize = 6;
const TIME_BYTES: usize = 5;
const PATH_BYTES: usize = 4096;

/// The choices of a row: those there are and, if it is not one of them, what the file says,
/// kept in the order of the list.
fn choices(list: &[u16], now: u16) -> Vec<u16> {
    let mut found = list.to_vec();
    if !found.contains(&now) {
        found.push(now);
        found.sort_unstable();
        if list.first() > list.last() {
            found.reverse();
        }
    }
    found
}

fn at(list: &[u16], now: u16) -> usize {
    list.iter().position(|item| *item == now).unwrap_or(0)
}

fn labels(list: &[u16], unit: &str) -> Vec<String> {
    list.iter().map(|item| format!("{item} {unit}")).collect()
}

fn choice(label: impl Into<String>, list: &[u16], now: u16, unit: &str) -> OptionRow {
    let list = choices(list, now);
    OptionRow::choice(label, labels(&list, unit), at(&list, now))
}

fn clock_row(label: String, minute: u16) -> OptionRow {
    let allowed = |c: char| c.is_ascii_digit() || c == ':';
    OptionRow::text(label, format_clock(minute), allowed, TIME_BYTES, "")
}

pub fn open(wish: &Wish, monitors: &[String]) -> OptionForm {
    let night = &wish.night;
    let mut rows = vec![
        OptionRow::toggle(t!("row_night"), night.enabled),
        choice(t!("row_day"), &DAYS, night.day.get(), "K"),
        choice(t!("row_warm"), &WARMS, night.night.get(), "K"),
        clock_row(t!("row_from").into_owned(), night.from),
        clock_row(t!("row_to").into_owned(), night.to),
        choice(t!("row_change"), &CHANGES, night.transition, "min"),
    ];
    for name in monitors {
        rows.push(OptionRow::text(
            t!("row_profile", name = name),
            wish.profile_of(name).unwrap_or(""),
            |c| !c.is_control(),
            PATH_BYTES,
            t!("no_profile"),
        ));
    }
    OptionForm::new(t!("color_title"), rows)
}

/// Whether a path is a profile with a curve for the screen, which the compositor can read.
fn check(path: &str) -> Result<(), String> {
    if !path.starts_with('/') {
        return Err(t!("profile_absolute").into_owned());
    }
    let bytes = read_bounded(Path::new(path), MAX_PROFILE_BYTES)
        .map_err(|error| t!("profile_unreadable", error = error).into_owned())?;
    match vcgt(&bytes) {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(t!("profile_no_curve").into_owned()),
        Err(error) => Err(t!("profile_invalid", error = format!("{error:?}")).into_owned()),
    }
}

fn picked(list: &[u16], now: u16, form: &OptionForm, row: usize) -> u16 {
    let list = choices(list, now);
    list.get(form.chosen(row)).copied().unwrap_or(now)
}

/// What the form asks for, on top of what the file said: the profiles of monitors that are not
/// there now are kept. `Err` has the row to blame and why.
pub fn read(form: &OptionForm, wish: &Wish, monitors: &[String]) -> Result<Wish, (usize, String)> {
    let before = &wish.night;
    let time =
        |row: usize| parse_clock(form.typed(row).trim()).ok_or((row, t!("bad_time").into_owned()));
    let night = NightLight {
        enabled: form.toggled(NIGHT),
        day: Kelvin::new(picked(&DAYS, before.day.get(), form, DAY)),
        night: Kelvin::new(picked(&WARMS, before.night.get(), form, WARM)),
        from: time(FROM)?,
        to: time(TO)?,
        transition: picked(&CHANGES, before.transition, form, CHANGE),
    };
    let mut profiles: Vec<Profile> = wish
        .profiles
        .iter()
        .filter(|profile| !monitors.contains(&profile.monitor))
        .cloned()
        .collect();
    for (at, name) in monitors.iter().enumerate() {
        let row = FIXED_ROWS.saturating_add(at);
        let path = form.typed(row).trim();
        if path.is_empty() {
            continue;
        }
        check(path).map_err(|reason| (row, reason))?;
        profiles.push(Profile {
            monitor: name.clone(),
            path: path.to_owned(),
        });
    }
    if profiles.len() > MAX_PROFILES {
        return Err((FIXED_ROWS, t!("too_many_profiles").into_owned()));
    }
    Ok(Wish { night, profiles })
}

#[cfg(test)]
pub(crate) mod tests;
