//! The menu of the power profile indicator: the profiles of `power-profiles-daemon` and the
//! system profiles that `sysdeck-powerd` applies, in one list, then the savings and the way the
//! battery is charged. A choice is found by what was seen when the menu was built (the pins)
//! and checked again before it is done (see `sysdeck_power::indicator`). The password, when
//! polkit wants one, is asked by the agent of the session.

use rust_i18n::t;
use sysdeck_core::battery_charge::Mode as ChargeMode;
use sysdeck_core::power_profile::Profile as SystemProfile;
use sysdeck_core::power_saving::Saving;
use sysdeck_power::indicator::{self, Choice, Chosen, Pin, View};
use sysdeck_tray::{Entry, Toggle};

use super::entries::{entry, root_of, separator, short};
use crate::menu::Pins;

/// The first of the choices, numbered in the order they were seen.
const FIRST_CHOICE: i32 = 100;

fn daemon_label(name: &str) -> String {
    match name {
        "performance" => t!("bar.power_performance"),
        "balanced" => t!("bar.power_balanced"),
        "power-saver" => t!("bar.power_saver"),
        other => return short(other),
    }
    .into_owned()
}

fn system_label(profile: SystemProfile) -> String {
    match profile {
        SystemProfile::FullPerformance => t!("bar.power_sys_full_performance"),
        SystemProfile::Performance => t!("bar.power_sys_performance"),
        SystemProfile::Balanced => t!("bar.power_sys_balanced"),
        SystemProfile::PowerSave => t!("bar.power_sys_power_save"),
    }
    .into_owned()
}

fn saving_label(saving: Saving) -> String {
    match saving {
        Saving::UsbAutosuspend => t!("bar.power_saving_usb"),
        Saving::SataLinkPower => t!("bar.power_saving_sata"),
    }
    .into_owned()
}

fn charge_label(mode: ChargeMode) -> String {
    match mode {
        ChargeMode::Full => t!("bar.power_charge_full"),
        ChargeMode::Limit80 => t!("bar.power_charge_limit_80"),
        ChargeMode::Bypass => t!("bar.power_charge_bypass"),
    }
    .into_owned()
}

fn heading(label: String) -> Entry {
    Entry {
        enabled: false,
        ..entry(0, label)
    }
}

/// The entries of one group, numbered from `first`, with the pins they stand for. A switch is
/// a check and a choice among several is a radio.
fn group<T: Clone>(
    title: String,
    choices: &[Choice<T>],
    radio: bool,
    label: impl Fn(&T) -> String,
    out: &mut (Vec<Entry>, Vec<Pin>),
) {
    if choices.is_empty() {
        return;
    }
    if !out.0.is_empty() {
        out.0.push(separator());
    }
    out.0.push(heading(title));
    for choice in choices {
        let id = FIRST_CHOICE + i32::try_from(out.1.len()).unwrap_or(i32::MAX - FIRST_CHOICE);
        out.0.push(Entry {
            enabled: choice.enabled,
            toggle: Some(if radio {
                Toggle::Radio(choice.on)
            } else {
                Toggle::Check(choice.on)
            }),
            ..entry(id, label(&choice.what))
        });
        out.1.push(choice.pin.clone());
    }
}

/// The menu for `view`, and the choices its entries stand for.
pub fn build(view: &View) -> (Entry, Pins) {
    let mut out = (Vec::new(), Vec::new());
    group(
        t!("bar.power_daemon_title").into_owned(),
        &view.profiles,
        true,
        |name| daemon_label(name),
        &mut out,
    );
    group(
        t!("bar.power_system_title").into_owned(),
        &view.system,
        true,
        |profile| system_label(*profile),
        &mut out,
    );
    group(
        t!("bar.power_savings_title").into_owned(),
        &view.savings,
        false,
        |saving| saving_label(*saving),
        &mut out,
    );
    group(
        t!("bar.power_charge_title").into_owned(),
        &view.charge,
        true,
        |mode| charge_label(*mode),
        &mut out,
    );
    (root_of(out.0), Pins::Power(out.1))
}

/// The menu as it is now, if the daemon is there. Blocks.
pub fn read() -> Option<(Entry, Pins)> {
    indicator::read().map(|view| build(&view))
}

/// Does what the entry `id` asks. Blocks. Says whether it was done.
pub fn click(id: i32, pins: &Pins) -> bool {
    let Pins::Power(seen) = pins else {
        return false;
    };
    let Some(pin) = id
        .checked_sub(FIRST_CHOICE)
        .and_then(|at| usize::try_from(at).ok())
        .and_then(|at| seen.get(at))
    else {
        return false;
    };
    indicator::choose(pin) == Chosen::Done
}

#[cfg(test)]
mod tests;
