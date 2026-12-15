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

mod profile;
mod scheduler;
mod supply;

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
use profile::{describe, profile_line};
use scheduler::scheduler_lines;
use supply::supply_lines;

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
