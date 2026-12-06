//! A unit file of the user's, as the lines of a NixOS configuration (`systemd.user.services` and
//! `systemd.user.timers`). Every value is escaped as Nix reads it.

use super::{Kind, NewUnit, Restart, ServiceSpec, TimerSpec, When};
use crate::nix::{Config, Value};

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn attrs(pairs: Vec<(&str, Value)>) -> Value {
    Value::Attrs(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// The lines for `unit`, for `config` to carry on with.
pub fn add(config: &mut Config, unit: &NewUnit) {
    match unit {
        NewUnit::Service(spec) => service(config, spec),
        NewUnit::Timer(spec) => timer(config, spec),
    }
}

fn service(config: &mut Config, spec: &ServiceSpec) {
    let mut run = vec![
        (
            "Type",
            text(match spec.kind {
                Kind::Simple => "simple",
                Kind::Oneshot => "oneshot",
            }),
        ),
        ("ExecStart", text(&spec.command)),
    ];
    if spec.kind == Kind::Simple && spec.restart != Restart::No {
        run.push((
            "Restart",
            text(match spec.restart {
                Restart::OnFailure => "on-failure",
                _ => "always",
            }),
        ));
    }
    if !spec.working_dir.is_empty() {
        run.push(("WorkingDirectory", text(&spec.working_dir)));
    }
    let mut unit = vec![
        ("description", text(&spec.description)),
        ("serviceConfig", attrs(run)),
    ];
    if let Some(target) = spec.target.unit() {
        unit.push(("wantedBy", Value::List(vec![text(target)])));
    }
    config.set_in(&["systemd", "user", "services", &spec.name], attrs(unit));
}

fn timer(config: &mut Config, spec: &TimerSpec) {
    let mut when = match &spec.when {
        When::Calendar(t) => vec![("OnCalendar", text(t.trim()))],
        When::AfterBoot(t) => vec![("OnBootSec", text(t.trim()))],
        // An `Every` timer counts from the last run, so it also has a first one at boot.
        When::Every(t) => vec![
            ("OnUnitActiveSec", text(t.trim())),
            ("OnBootSec", text("1min")),
        ],
    };
    if spec.persistent && matches!(spec.when, When::Calendar(_)) {
        when.push(("Persistent", Value::Bool(true)));
    }
    when.push(("Unit", text(&spec.service())));
    let unit = vec![
        ("timerConfig", attrs(when)),
        ("wantedBy", Value::List(vec![text("timers.target")])),
    ];
    config.set_in(&["systemd", "user", "timers", &spec.name], attrs(unit));
}

#[cfg(test)]
mod tests;
