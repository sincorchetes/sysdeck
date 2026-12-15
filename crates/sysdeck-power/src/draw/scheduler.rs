//! The scheduler of the CPU.

use super::*;

/// The scheduler of the CPU: which one is in charge, how it was started, who runs it, and what
/// can be done about it.
pub(super) fn scheduler_lines(scheduler: Option<&Scheduler>) -> Vec<Line<'static>> {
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
