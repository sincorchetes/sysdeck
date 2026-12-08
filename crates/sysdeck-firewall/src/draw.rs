//! Drawing of the Firewall work area: a tab bar and the active tab's content.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::Tabs,
};
use sysdeck_panel::palette;

use crate::{Load, panel::FirewallPanel, rules_text, rules_view::Tab, status_text};

pub fn draw(panel: &mut FirewallPanel, frame: &mut Frame, area: Rect) {
    if let Some(zones) = &panel.zones {
        return zones.draw(frame, area);
    }
    if let Some(ufw) = &panel.ufw {
        return ufw.draw(frame, area);
    }
    let [bar, content] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    frame.render_widget(tab_bar(panel), bar);
    let lines = lines(panel);
    panel.scroll.show(frame, content, lines);
}

fn tab_bar(panel: &FirewallPanel) -> Tabs<'static> {
    let tabs = panel.tabs();
    let active = panel.active_tab();
    let selected = tabs.iter().position(|t| *t == active).unwrap_or(0);
    Tabs::new(tabs.iter().map(rules_text::tab_label))
        .select(selected)
        .style(Style::new().fg(palette::muted()))
        .highlight_style(
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        )
        .divider("│")
}

/// Content of the active tab. Status shows the services, plus a notice while the rules
/// are not there; the other tabs list rules and only exist once they are.
fn lines(panel: &FirewallPanel) -> Vec<Line<'static>> {
    match (panel.active_tab(), &panel.rules) {
        (Tab::Status, rules) => {
            let mut out: Vec<Line<'static>> = status_text::lines(&panel.status)
                .into_iter()
                .map(Line::from)
                .collect();
            let notice = rules_text::notice(rules);
            if !notice.is_empty() {
                out.push(Line::from(""));
                out.extend(notice);
            }
            out
        }
        (tab, Load::Ready(rules)) => rules_text::list(rules, &tab),
        // `active_tab` only returns a rules tab once the rules are loaded.
        _ => vec![],
    }
}

#[cfg(test)]
mod tests;
