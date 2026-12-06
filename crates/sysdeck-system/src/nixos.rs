//! What the panel shows, as the lines of a NixOS configuration: the name of the machine, the
//! time zone and time service, the language and the keymap of the console. sysdeck writes
//! none of it; the user reads it and copies it where their configuration is.

use sysdeck_core::{
    nix::{Config, Value},
    system_settings,
};

use crate::model::{Host, Locale, Snapshot, Time};

/// The configuration for what was read, or `None` on a machine that is not declarative or when
/// nothing was read.
pub fn config(snapshot: &Snapshot) -> Option<String> {
    if !snapshot.declarative {
        return None;
    }
    let mut config = Config::default();
    config.comment("What this machine has now, from the System panel.");
    snapshot
        .host
        .as_ref()
        .inspect(|host| name(&mut config, host));
    snapshot
        .time
        .as_ref()
        .inspect(|time| clock(&mut config, time));
    snapshot
        .locale
        .as_ref()
        .inspect(|locale| language(&mut config, locale));
    (!config.is_empty()).then(|| config.render())
}

fn name(config: &mut Config, host: &Host) {
    let name = [&host.static_name, &host.hostname]
        .into_iter()
        .find(|name| !name.is_empty());
    if let Some(name) = name.filter(|name| system_settings::hostname(name).is_ok()) {
        config.set("networking.hostName", Value::Text(name.clone()));
    }
}

fn clock(config: &mut Config, time: &Time) {
    if !time.zone.is_empty() && system_settings::timezone(&time.zone).is_ok() {
        config.set("time.timeZone", Value::Text(time.zone.clone()));
    }
    if time.can_ntp {
        config.set("services.timesyncd.enable", Value::Bool(time.ntp));
    }
    if time.local_rtc {
        config.set("time.hardwareClockInLocalTime", Value::Bool(true));
    }
}

fn language(config: &mut Config, locale: &Locale) {
    if !locale.lang.is_empty() && system_settings::locale(&locale.lang).is_ok() {
        config.set("i18n.defaultLocale", Value::Text(locale.lang.clone()));
    }
    for entry in &locale.variables {
        let Some((name, value)) = entry.split_once('=') else {
            continue;
        };
        if name.starts_with("LC_") && system_settings::locale(value).is_ok() {
            config.set(
                &format!("i18n.extraLocaleSettings.{name}"),
                Value::Text(value.to_owned()),
            );
        }
    }
    if !locale.keymap.is_empty() && system_settings::keymap(&locale.keymap).is_ok() {
        config.set("console.keyMap", Value::Text(locale.keymap.clone()));
    }
}

#[cfg(test)]
mod tests;
