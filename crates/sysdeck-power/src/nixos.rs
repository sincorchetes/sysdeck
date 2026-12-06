//! What the panel shows, as the lines of a NixOS configuration: the profile daemon, the governor
//! a system profile set, how the battery is charged, the savings that are on, and the scheduler
//! of the CPU. sysdeck writes none of it; the user reads it and copies it where their
//! configuration is.
//!
//! Only what the user chose is written, not what the machine came with: a governor only when a
//! system profile of ours set it, a charge mode only when it is not the full charge, a saving
//! only when it is on.

use sysdeck_core::{
    battery_charge::Mode,
    nix::{Config, Value},
    power_saving::{Saving, State},
};

use crate::model::{Scheduler, Snapshot, System};

/// The configuration for what was read, or `None` on a machine that is not declarative or when
/// there is nothing chosen to write.
pub fn config(snapshot: &Snapshot, declarative: bool) -> Option<String> {
    if !declarative {
        return None;
    }
    let mut config = Config::default();
    config.comment("What this machine has now, from the Power panel.");
    if !snapshot.profiles.is_empty() {
        config.set("services.power-profiles-daemon.enable", Value::Bool(true));
    }
    if let Some(system) = &snapshot.system {
        governor(&mut config, system);
        at_boot(&mut config, system);
    }
    if let Some(scheduler) = snapshot.scheduler.as_ref().filter(|s| s.running) {
        scx(&mut config, scheduler);
    }
    (!config.is_empty()).then(|| config.render())
}

fn governor(config: &mut Config, system: &System) {
    if let (Some(governor), Some(_)) = (&system.governor, system.active) {
        config.set(
            "powerManagement.cpuFreqGovernor",
            Value::Text(governor.clone()),
        );
    }
}

/// What is written to a file of `/sys` when the machine starts, which is how NixOS keeps a
/// charge limit or a power saving: `systemd.tmpfiles` writes the value to every file the glob
/// finds.
fn at_boot(config: &mut Config, system: &System) {
    let mut rules = Vec::new();
    let mut write = |path: &str, value: &str| {
        rules.push(Value::Text(format!("w {path} - - - - {value}")));
    };
    match system.charge.as_ref().and_then(|c| c.active) {
        Some(Mode::Limit80) => write(
            "/sys/class/power_supply/BAT*/charge_control_end_threshold",
            "80",
        ),
        Some(Mode::Bypass) => write(
            "/sys/class/power_supply/BAT*/charge_behaviour",
            "inhibit-charge",
        ),
        Some(Mode::Full) | None => {}
    }
    let on = |saving| {
        system
            .savings
            .iter()
            .any(|(s, state)| *s == saving && *state == State::On)
    };
    if on(Saving::SataLinkPower) {
        write(
            "/sys/class/scsi_host/host*/link_power_management_policy",
            Saving::SataLinkPower.value(true),
        );
    }
    if on(Saving::UsbAutosuspend) {
        config.comment(
            "USB autosuspend is on, but it is not written: it leaves out keyboards and mice, \
             and a file of /sys cannot say that.",
        );
    }
    if !rules.is_empty() {
        config.set("systemd.tmpfiles.rules", Value::List(rules));
    }
}

/// `services.scx`: the scheduler is named like its program (`scx_lavd`), and the arguments it
/// was started with are kept when they are plain.
fn scx(config: &mut Config, scheduler: &Scheduler) {
    let Some(program) = program(&scheduler.name) else {
        return;
    };
    config.set("services.scx.enable", Value::Bool(true));
    config.set("services.scx.scheduler", Value::Text(program));
    let args: Vec<Value> = scheduler
        .args
        .iter()
        .flat_map(|a| a.split_whitespace())
        .filter(|a| plain_argument(a))
        .map(|a| Value::Text(a.to_owned()))
        .collect();
    if !args.is_empty() {
        config.set("services.scx.extraArgs", Value::List(args));
    }
}

/// `scx_lavd` from the name the kernel gives (`lavd_1.1.4_g...`): what comes before the version.
fn program(name: &str) -> Option<String> {
    let mut parts = name.split('_');
    let mut base = parts.next()?.to_owned();
    for part in parts {
        if part.starts_with(|c: char| c.is_ascii_digit()) {
            break;
        }
        base = format!("{base}_{part}");
    }
    let plain = !base.is_empty() && base.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    plain.then(|| format!("scx_{base}"))
}

fn plain_argument(argument: &str) -> bool {
    argument.starts_with('-')
        && argument.len() <= 64
        && argument
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '=' | '.' | ',' | ':'))
}

#[cfg(test)]
mod tests;
