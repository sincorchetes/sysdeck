//! Where the power comes from: the supply, the batteries and how long they last.

use super::*;

pub(super) fn supply_lines(supply: Option<&Supply>) -> Vec<Line<'static>> {
    let Some(supply) = supply else {
        return vec![muted(&t!("no_upower"))];
    };
    let kind = if supply.laptop {
        t!("kind_laptop")
    } else {
        t!("kind_desktop")
    };
    let source = if supply.on_battery {
        t!("on_battery")
    } else {
        t!("on_ac")
    };
    let color = if supply.on_battery {
        palette::warn()
    } else {
        palette::good()
    };
    let mut lines = vec![Line::from(vec![
        Span::styled(
            format!(" {:<16}", t!("source_title")),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(
            source.to_string(),
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("  ({kind})"), Style::new().fg(palette::muted())),
    ])];
    lines.extend(supply.batteries.iter().map(battery_line));
    lines
}

fn battery_line(battery: &Battery) -> Line<'static> {
    let state = match battery.charge {
        Charge::Charging => t!("charging"),
        Charge::Discharging => t!("discharging"),
        Charge::Empty => t!("empty"),
        Charge::Full => t!("full"),
        Charge::Unknown => t!("unknown_charge"),
    };
    let mut parts = vec![format!("{} %", battery.percentage), state.to_string()];
    if let Some(minutes) = battery.minutes {
        let key = if battery.charge == Charge::Charging {
            "until_full"
        } else {
            "left"
        };
        parts.push(t!(key, time = duration(minutes)).into_owned());
    }
    if let Some(milliwatts) = battery.milliwatts {
        parts.push(format!(
            "{}.{} W",
            milliwatts / 1000,
            milliwatts % 1000 / 100
        ));
    }
    if let Some(health) = battery.health {
        parts.push(t!("health", percent = health).into_owned());
    }
    muted_line(&format!(
        "   {}  {}",
        clean(&battery.model),
        parts.join(" \u{b7} ")
    ))
}

/// `2 h 10 min`, or `45 min`.
fn duration(minutes: u32) -> String {
    if minutes >= 60 {
        t!(
            "hours_minutes",
            hours = minutes / 60,
            minutes = minutes % 60
        )
        .into_owned()
    } else {
        t!("only_minutes", minutes = minutes).into_owned()
    }
}
