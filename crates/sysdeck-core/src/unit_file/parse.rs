//! Reading back a unit file that [`super::NewUnit::render`] made. It is the strict inverse: the
//! file is only taken if writing the spec that was read gives the very same text, so a file
//! someone edited, or wrote by hand, is not taken for one of ours and nothing is guessed.

use super::{Kind, NewUnit, Restart, ServiceSpec, Target, TimerSpec, When};

/// One `key=value` of a file, with the section it is in.
struct Line<'a> {
    section: &'a str,
    key: &'a str,
    value: &'a str,
}

/// The unit that `text` is the file `file_name` of, if `render` would write exactly that.
pub fn parse(file_name: &str, text: &str) -> Option<NewUnit> {
    let lines = lines(text)?;
    let get = |section: &str, key: &str| {
        lines
            .iter()
            .find(|l| l.section == section && l.key == key)
            .map(|l| l.value)
    };
    let unit = match (
        file_name.strip_suffix(".service"),
        file_name.strip_suffix(".timer"),
    ) {
        (Some(name), _) => NewUnit::Service(service(name, get)?),
        (_, Some(name)) => NewUnit::Timer(timer(name, get)?),
        _ => return None,
    };
    (unit.check().is_ok() && unit.render() == text).then_some(unit)
}

fn lines(text: &str) -> Option<Vec<Line<'_>>> {
    let mut section = "";
    let mut lines = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
        } else {
            let (key, value) = line.split_once('=')?;
            lines.push(Line {
                section,
                key,
                value,
            });
        }
    }
    Some(lines)
}

fn service<'a>(name: &str, get: impl Fn(&str, &str) -> Option<&'a str>) -> Option<ServiceSpec> {
    let kind = match get("Service", "Type")? {
        "simple" => Kind::Simple,
        "oneshot" => Kind::Oneshot,
        _ => return None,
    };
    let restart = match (kind, get("Service", "Restart")) {
        (Kind::Oneshot, _) | (_, Some("no")) => Restart::No,
        (_, Some("on-failure")) => Restart::OnFailure,
        (_, Some("always")) => Restart::Always,
        _ => return None,
    };
    let target = match get("Install", "WantedBy") {
        None => Target::Manual,
        Some("default.target") => Target::Default,
        Some("graphical-session.target") => Target::GraphicalSession,
        Some(_) => return None,
    };
    Some(ServiceSpec {
        name: name.to_owned(),
        description: get("Unit", "Description")?.to_owned(),
        command: get("Service", "ExecStart")?.to_owned(),
        kind,
        restart,
        working_dir: get("Service", "WorkingDirectory")
            .unwrap_or_default()
            .to_owned(),
        target,
    })
}

fn timer<'a>(name: &str, get: impl Fn(&str, &str) -> Option<&'a str>) -> Option<TimerSpec> {
    let when = if let Some(text) = get("Timer", "OnCalendar") {
        When::Calendar(text.to_owned())
    } else if let Some(text) = get("Timer", "OnUnitActiveSec") {
        When::Every(text.to_owned())
    } else {
        When::AfterBoot(get("Timer", "OnBootSec")?.to_owned())
    };
    let unit = get("Timer", "Unit")?;
    Some(TimerSpec {
        name: name.to_owned(),
        activates: if unit == format!("{name}.service") {
            String::new()
        } else {
            unit.to_owned()
        },
        when,
        persistent: get("Timer", "Persistent") == Some("true"),
    })
}

#[cfg(test)]
mod tests;
