//! The firewall rules list: rows from [`crate::rules_view`] rendered as text.

use ratatui::{
    style::{Modifier, Style},
    text::Line,
};
use rust_i18n::t;
use sysdeck_core::netfilter::{Rule, Verdict};

use crate::{
    Load, RulesFailure,
    rules_view::{self, Row, Tab},
};
use sysdeck_panel::palette;

/// What to say about the rules when there is no list to show: not asked for yet,
/// loading, failed, or empty. Nothing once they are loaded (the tabs list them).
pub fn notice(state: &Load<Vec<Rule>, RulesFailure>) -> Vec<Line<'static>> {
    match state {
        Load::Idle => vec![],
        Load::Loading => vec![Line::from(t!("firewall.rules_loading").into_owned())],
        Load::Failed(failure) => vec![Line::from(failure_message(failure))],
        Load::Ready(rules) if rules.is_empty() => {
            vec![Line::from(t!("firewall.rules_empty").into_owned())]
        }
        Load::Ready(_) => vec![],
    }
}

/// The rules a tab lists.
pub fn list(rules: &[Rule], tab: &Tab) -> Vec<Line<'static>> {
    rules_view::rows_of(rules, tab)
        .iter()
        .map(row_line)
        .collect()
}

/// The text on a tab of the bar.
pub fn tab_label(tab: &Tab) -> String {
    match tab {
        Tab::Status => t!("firewall.tab_status").into_owned(),
        Tab::All => t!("firewall.tab_all").into_owned(),
        Tab::Interface(Some(name)) => name.clone(),
        Tab::Interface(None) => t!("firewall.any_interface").into_owned(),
    }
}

fn failure_message(failure: &RulesFailure) -> String {
    match failure {
        RulesFailure::Denied => t!("firewall.rules_denied").into_owned(),
        RulesFailure::Unavailable => t!("firewall.rules_unavailable").into_owned(),
        RulesFailure::Other(reason) => t!("firewall.rules_error", reason = reason).into_owned(),
    }
}

fn row_line(row: &Row) -> Line<'static> {
    match row {
        Row::Header(interface) => Line::styled(
            interface
                .clone()
                .unwrap_or_else(|| t!("firewall.any_interface").into_owned()),
            Style::new()
                .fg(palette::ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Row::Rule(rule) => Line::from(rule_text(rule)),
    }
}

/// `ip6 filter/nixos-fw  tcp:22  → jump nixos-fw-accept  3 pkts, 180 B`
fn rule_text(rule: &Rule) -> String {
    let mut parts = vec![
        format!("  {:<3} {}/{}", rule.family, rule.table, rule.chain),
        matches_text(rule),
    ];
    // The heading is the inbound interface; show the outbound one when both are set.
    if let (Some(_), Some(out)) = (&rule.iif, &rule.oif) {
        parts.push(t!("firewall.out_interface", name = out).into_owned());
    }
    if let Some(name) = &rule.not_iif {
        parts.push(t!("firewall.not_in_interface", name = name).into_owned());
    }
    if let Some(name) = &rule.not_oif {
        parts.push(t!("firewall.not_out_interface", name = name).into_owned());
    }
    parts.push(format!("→ {}", verdict_text(&rule.verdict)));
    parts.push(
        t!(
            "firewall.counters",
            packets = rule.packets.to_string(),
            bytes = human_bytes(rule.bytes)
        )
        .into_owned(),
    );
    parts.retain(|p| !p.is_empty());
    parts.join("  ")
}

fn matches_text(rule: &Rule) -> String {
    match (&rule.protocol, rule.dport) {
        (Some(protocol), Some(port)) => format!("{protocol}:{port}"),
        (Some(protocol), None) => protocol.clone(),
        (None, Some(port)) => format!(":{port}"),
        (None, None) => String::new(),
    }
}

fn verdict_text(verdict: &Verdict) -> String {
    match verdict {
        Verdict::Accept => t!("verdict.accept").into_owned(),
        Verdict::Drop => t!("verdict.drop").into_owned(),
        Verdict::Reject => t!("verdict.reject").into_owned(),
        Verdict::Return => t!("verdict.return").into_owned(),
        Verdict::Queue => t!("verdict.queue").into_owned(),
        Verdict::Continue => t!("verdict.continue").into_owned(),
        Verdict::Jump(target) => t!("verdict.jump", target = target).into_owned(),
    }
}

/// `512 B`, `1.5 KiB`, `16.9 GiB`.
fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests;
