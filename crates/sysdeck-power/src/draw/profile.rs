//! A profile of the daemon as the panel lists it, and what it is for.

use super::*;

pub(super) fn profile_line(
    profile: &Profile,
    snapshot: &Snapshot,
    under_cursor: bool,
) -> Line<'static> {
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
pub(super) fn describe(name: &str) -> (String, String) {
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
