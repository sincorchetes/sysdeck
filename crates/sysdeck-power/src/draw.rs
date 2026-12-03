//! Drawing the Power panel: where the power comes from, the profiles, and what holds them back.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use crate::{auto, charge, profiles};
use crate::{
    model::{
        Battery, Charge, Machine, Profile, Refusal, Scheduler, Snapshot, Supply, System,
        SystemProfile, clean,
    },
    panel::{PowerPanel, Row},
    power::Failure,
    savings,
};

pub fn draw(panel: &mut PowerPanel, frame: &mut Frame, area: Rect) {
    let lines = match &panel.status {
        Load::Idle | Load::Loading => vec![muted(&t!("loading"))],
        Load::Failed(Failure::Unavailable) => vec![bad(&t!("unavailable"))],
        Load::Failed(Failure::Other(error)) => vec![bad(&t!("failed", error = error))],
        Load::Ready(_) => ready(panel, area),
    };
    frame.render_widget(Paragraph::new(lines), area);
}

/// Everything, once it has been read. Where each row is drawn is kept for the clicks.
fn ready(panel: &mut PowerPanel, area: Rect) -> Vec<Line<'static>> {
    let Some(snapshot) = panel.snapshot().cloned() else {
        return vec![];
    };
    let mut lines = supply_lines(snapshot.supply.as_ref());
    let cursor = panel.rows().get(panel.cursor()).cloned();
    let mut hits = vec![];
    let mut place = |lines: &Vec<Line<'static>>, row: Row| {
        let y = area
            .y
            .saturating_add(u16::try_from(lines.len()).unwrap_or(u16::MAX));
        hits.push((y, row));
    };
    lines.push(Line::raw(""));
    lines.push(heading(&t!("profiles_title")));
    for profile in panel.profiles() {
        let row = Row::Daemon(profile.name.clone());
        place(&lines, row.clone());
        lines.push(profile_line(
            profile,
            &snapshot,
            cursor.as_ref() == Some(&row),
        ));
    }
    lines.push(Line::raw(""));
    lines.push(heading(&system_title(snapshot.system.as_ref())));
    match &snapshot.system {
        None => lines.push(muted(&t!("no_system"))),
        Some(system) => {
            for (profile, why) in &system.profiles {
                let row = Row::System(*profile);
                place(&lines, row.clone());
                lines.push(system_line(
                    *profile,
                    *why,
                    system.active,
                    cursor.as_ref() == Some(&row),
                ));
            }
        }
    }
    if auto::applies(&snapshot) {
        lines.push(auto::line(panel.auto));
    }
    if let Some(system) = snapshot.system.as_ref().filter(|s| !s.savings.is_empty()) {
        lines.push(Line::raw(""));
        lines.push(heading(&t!("savings_title")));
        for (saving, state) in &system.savings {
            let row = Row::Saving(*saving);
            place(&lines, row.clone());
            lines.push(savings::line(
                *saving,
                *state,
                cursor.as_ref() == Some(&row),
            ));
        }
    }
    if let Some(charge) = snapshot.system.as_ref().and_then(|s| s.charge.as_ref()) {
        lines.push(Line::raw(""));
        lines.push(heading(&t!("charge_title")));
        for mode in &charge.modes {
            let row = Row::Charge(*mode);
            place(&lines, row.clone());
            lines.push(charge::line(
                *mode,
                charge.active,
                cursor.as_ref() == Some(&row),
            ));
        }
    }
    lines.push(Line::raw(""));
    lines.push(heading(&t!("profiles_mine_title")));
    if panel.mine.is_empty() {
        lines.push(muted(&t!("p_none")));
    }
    for profile in &panel.mine {
        let row = Row::Mine(profile.name.clone());
        place(&lines, row.clone());
        lines.push(profiles::line(profile, cursor.as_ref() == Some(&row)));
    }
    panel.hits = hits;
    panel.columns = (area.x, area.x.saturating_add(area.width));
    lines.extend(scheduler_lines(snapshot.scheduler.as_ref()));
    lines.extend(tail_lines(&snapshot));
    if let Some(name) = &panel.asking {
        lines.push(Line::raw(""));
        lines.push(warn(&t!("p_delete_question", name = clean(name))));
    } else if let Some(notice) = &panel.notice {
        lines.push(Line::raw(""));
        lines.push(bad(notice));
    } else if panel.pending > 0 {
        lines.push(Line::raw(""));
        lines.push(muted(&t!("working")));
    }
    lines
}

/// The title of the system profiles, with what kind of machine it is and what it runs on.
fn system_title(system: Option<&System>) -> String {
    let Some(system) = system else {
        return t!("system_title").into_owned();
    };
    let kind = match (system.machine, system.on_battery) {
        (Machine::Desktop, _) => t!("kind_desktop_short"),
        (Machine::Laptop, false) => t!("kind_laptop_ac"),
        (Machine::Laptop, true) => t!("kind_laptop_battery"),
    };
    t!("system_title_with", kind = kind).into_owned()
}

fn system_line(
    profile: SystemProfile,
    refusal: Option<Refusal>,
    active: Option<SystemProfile>,
    under_cursor: bool,
) -> Line<'static> {
    let on = active == Some(profile);
    let mark = if on { "\u{25cf}" } else { "\u{25cb}" };
    let (label, what) = match profile {
        SystemProfile::FullPerformance => (t!("sys_full_performance"), t!("what_full_performance")),
        SystemProfile::Performance => (t!("sys_performance"), t!("what_sys_performance")),
        SystemProfile::Balanced => (t!("sys_balanced"), t!("what_sys_balanced")),
        SystemProfile::PowerSave => (t!("sys_power_save"), t!("what_sys_power_save")),
    };
    let held = match refusal {
        Some(Refusal::NeedsMains) => format!("  ({})", t!("needs_mains_short")),
        Some(Refusal::NothingToSet) => format!("  ({})", t!("not_here_short")),
        None => String::new(),
    };
    let color = match (on, refusal.is_some()) {
        (true, _) => palette::accent(),
        (false, true) => palette::muted(),
        (false, false) => palette::text(),
    };
    let line = Line::from(vec![
        Span::styled(
            format!(" {mark} {label:<18}"),
            Style::new().fg(color).add_modifier(if on {
                Modifier::BOLD
            } else {
                Modifier::empty()
            }),
        ),
        Span::styled(format!("{what}{held}"), Style::new().fg(palette::muted())),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn supply_lines(supply: Option<&Supply>) -> Vec<Line<'static>> {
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

fn profile_line(profile: &Profile, snapshot: &Snapshot, under_cursor: bool) -> Line<'static> {
    let active = snapshot.active == profile.name;
    let mark = if active { "\u{25cf}" } else { "\u{25cb}" };
    let (label, what) = describe(&profile.name);
    let mut spans = vec![
        Span::styled(
            format!(" {mark} {label:<14}"),
            Style::new()
                .fg(if active {
                    palette::accent()
                } else {
                    palette::text()
                })
                .add_modifier(if active {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                }),
        ),
        Span::styled(what, Style::new().fg(palette::muted())),
    ];
    if !profile.driver.is_empty() {
        spans.push(Span::styled(
            format!("  [{}]", clean(&profile.driver)),
            Style::new().fg(palette::muted()),
        ));
    }
    let line = Line::from(spans);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

/// The name of a profile for the user, and what it is for.
fn describe(name: &str) -> (String, String) {
    match name {
        "performance" => (
            t!("profile_performance").into_owned(),
            t!("what_performance").into_owned(),
        ),
        "balanced" => (
            t!("profile_balanced").into_owned(),
            t!("what_balanced").into_owned(),
        ),
        "power-saver" => (
            t!("profile_power_saver").into_owned(),
            t!("what_power_saver").into_owned(),
        ),
        other => (clean(other), String::new()),
    }
}

/// The scheduler of the CPU: which one is in charge, how it was started, who runs it, and what
/// can be done about it.
fn scheduler_lines(scheduler: Option<&Scheduler>) -> Vec<Line<'static>> {
    let mut lines = vec![Line::raw(""), heading(&t!("scheduler_title"))];
    let Some(scheduler) = scheduler else {
        lines.push(muted(&t!("scheduler_none")));
        return lines;
    };
    if !scheduler.running {
        lines.push(muted(&t!("scheduler_kernel")));
        return lines;
    }
    lines.push(Line::from(vec![
        Span::styled(
            format!(" \u{25cf} {}", clean(&scheduler.name)),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {}", t!("scheduler_ext")),
            Style::new().fg(palette::muted()),
        ),
    ]));
    let mut facts = vec![];
    if let Some(args) = &scheduler.args {
        facts.push(t!("scheduler_args", args = clean(args)).into_owned());
    }
    if let Some(rejected) = scheduler.rejected {
        facts.push(t!("scheduler_rejected", count = rejected).into_owned());
    }
    if scheduler.switch_all == Some(false) {
        facts.push(t!("scheduler_partial").into_owned());
    }
    if !facts.is_empty() {
        lines.push(muted_line(&format!("   {}", facts.join(" \u{b7} "))));
    }
    match &scheduler.unit {
        Some(unit) => {
            lines.push(muted_line(&format!(
                "   {}",
                t!("scheduler_unit", unit = clean(unit))
            )));
            if scheduler.declarative {
                lines.push(muted_line(&format!("   {}", t!("scheduler_declarative"))));
            }
            lines.push(muted_line(&format!("   {}", t!("scheduler_keys"))));
        }
        None => lines.push(muted_line(&format!("   {}", t!("scheduler_no_unit")))),
    }
    lines
}

/// What holds the profile back, who is holding it, and what the daemon does by itself.
fn tail_lines(snapshot: &Snapshot) -> Vec<Line<'static>> {
    let mut lines = vec![];
    if let Some(reason) = &snapshot.degraded {
        lines.push(Line::raw(""));
        lines.push(warn(&t!("degraded", reason = degraded_reason(reason))));
    }
    if !snapshot.holds.is_empty() {
        lines.push(Line::raw(""));
        lines.push(heading(&t!("holds_title")));
        for hold in &snapshot.holds {
            let (profile, _) = describe(&hold.profile);
            let text = t!(
                "hold",
                application = clean(&hold.application),
                profile = profile,
                reason = clean(&hold.reason)
            );
            lines.push(muted_line(&format!("   {text}")));
        }
    }
    if let Some(aware) = snapshot.battery_aware {
        lines.push(Line::raw(""));
        let key = if aware {
            "battery_aware_on"
        } else {
            "battery_aware_off"
        };
        lines.push(muted(&t!(key)));
    }
    lines
}

/// The reasons the daemon gives for holding the performance profile back.
fn degraded_reason(reason: &str) -> String {
    match reason {
        "lap-detected" => t!("reason_lap").into_owned(),
        "high-operating-temperature" => t!("reason_hot").into_owned(),
        other => clean(other),
    }
}

fn heading(text: &str) -> Line<'static> {
    Line::styled(
        format!(" {text}"),
        Style::new()
            .fg(palette::muted())
            .add_modifier(Modifier::BOLD),
    )
}

fn muted(text: &str) -> Line<'static> {
    muted_line(&format!(" {text}"))
}

fn muted_line(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::muted()))
}

fn bad(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::bad()))
}

fn warn(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::warn()))
}

#[cfg(test)]
mod tests;
