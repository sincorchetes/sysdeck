//! How the maintenance of the repository stands, under the heading: the state in a color, and when the last
//! round ended and what its check and its restore test said.

use ratatui::{
    style::{Color, Modifier, Style},
    text::Line,
};
use rust_i18n::t;
use sysdeck_panel::palette;

use super::clock::moment;
use crate::status::report::{Maintenance, MaintenanceState, Verdict};

/// The two lines: the state and the details of the last round. `read` is when the status was read, so that the
/// age of the round is the one that it had then.
pub(super) fn lines(said: &Maintenance, read: u64) -> Vec<Line<'static>> {
    let color = color(said.state);
    let key = format!("maintenance_state_{}", said.state.key());
    let first = Line::styled(
        format!(" {}: {}", t!("maintenance_title"), t!(key.as_str())),
        Style::new().fg(color).add_modifier(Modifier::BOLD),
    );
    let second = match said.at {
        Some(at) => t!(
            "maintenance_detail",
            when = moment(Some(at), read),
            check = verdict(said.check),
            restore = verdict(said.restore)
        ),
        None => t!("maintenance_never"),
    };
    vec![
        first,
        Line::styled(format!(" {second}"), Style::new().fg(palette::muted())),
    ]
}

/// The color of a state: good, muted, warn for what was cut or stopped and bad for a problem.
fn color(state: MaintenanceState) -> Color {
    match state {
        MaintenanceState::Ok => palette::good(),
        MaintenanceState::None => palette::muted(),
        MaintenanceState::Interrupted | MaintenanceState::Stale => palette::warn(),
        MaintenanceState::Failed | MaintenanceState::Unreadable | MaintenanceState::Unknown => {
            palette::bad()
        }
    }
}

fn verdict(verdict: Verdict) -> String {
    match verdict {
        Verdict::Ok => t!("maintenance_verdict_ok"),
        Verdict::Failed => t!("maintenance_verdict_failed"),
        Verdict::NotRun => t!("maintenance_verdict_not_run"),
    }
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_has_the_color_of_how_urgent_it_is() {
        for (state, want) in [
            (MaintenanceState::Ok, palette::good()),
            (MaintenanceState::None, palette::muted()),
            (MaintenanceState::Interrupted, palette::warn()),
            (MaintenanceState::Stale, palette::warn()),
            (MaintenanceState::Failed, palette::bad()),
            (MaintenanceState::Unreadable, palette::bad()),
            (MaintenanceState::Unknown, palette::bad()),
        ] {
            assert_eq!(color(state), want, "{state:?}");
        }
        // They are not all the same color.
        assert_ne!(palette::good(), palette::bad());
        assert_ne!(palette::warn(), palette::muted());
    }

    #[test]
    fn the_first_line_is_in_the_color_of_the_state_and_the_second_in_the_muted_one() {
        let said = |state| Maintenance {
            state,
            at: Some(1_700_000_000),
            check: Verdict::Ok,
            restore: Verdict::NotRun,
        };
        for state in [
            MaintenanceState::Ok,
            MaintenanceState::Failed,
            MaintenanceState::Stale,
        ] {
            let lines = lines(&said(state), 1_700_100_000);
            assert_eq!(lines.len(), 2);
            assert_eq!(lines[0].style.fg, Some(color(state)), "{state:?}");
            assert_eq!(lines[1].style.fg, Some(palette::muted()));
        }
    }
}
