//! Drawing the DNS panel: how the machine resolves names, the servers of each interface, how the
//! cache is doing, and what the last lookup answered.

use std::{collections::BTreeMap, net::IpAddr};

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use crate::{
    model::{Answer, Cache, Link, Protocol, Query, Snapshot, Source},
    panel::DnsPanel,
};

pub fn draw(panel: &mut DnsPanel, frame: &mut Frame, area: Rect) {
    let [body, foot] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    let lines = match &panel.status {
        Load::Idle | Load::Loading => {
            frame.render_widget(Paragraph::new(muted(&t!("loading"))), body);
            return;
        }
        Load::Failed(error) => {
            frame.render_widget(Paragraph::new(bad(&t!("failed", error = error))), body);
            return;
        }
        Load::Ready(snapshot) => content(snapshot, panel.looked.as_ref()),
    };
    panel.scroll.show(frame, body, lines);
}

fn footer(panel: &DnsPanel) -> Line<'static> {
    if let Some(notice) = &panel.notice {
        bad(notice)
    } else if panel.pending > 0 {
        muted(&t!("working"))
    } else {
        Line::raw("")
    }
}

fn content(snapshot: &Snapshot, looked: Option<&Result<Answer, String>>) -> Vec<Line<'static>> {
    let mut lines = status_lines(snapshot);
    lines.extend(server_lines(snapshot));
    lines.extend(domain_lines(snapshot));
    lines.extend(statistics_lines(snapshot));
    lines.extend(lookup_lines(snapshot, looked));
    lines
}

fn heading(text: &str) -> Line<'static> {
    Line::styled(
        text.to_owned(),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}

fn field(label: &str, value: String) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("  {label:<18}"), Style::new().fg(palette::muted())),
        Span::styled(value, Style::new().fg(palette::text())),
    ])
}

fn or_dash(text: &str) -> String {
    if text.is_empty() {
        "-".to_owned()
    } else {
        text.to_owned()
    }
}

fn status_lines(s: &Snapshot) -> Vec<Line<'static>> {
    let current = s.current.as_ref().map_or_else(
        || "-".to_owned(),
        |c| format!("{} ({})", c.address, s.link_name(c.link)),
    );
    vec![
        heading(&t!("status_title")),
        field(&t!("mode"), or_dash(&s.mode)),
        field(&t!("stub"), or_dash(&s.stub)),
        field(&t!("dnssec"), or_dash(&s.dnssec)),
        field(&t!("over_tls"), or_dash(&s.over_tls)),
        field(&t!("llmnr"), or_dash(&s.llmnr)),
        field(&t!("mdns"), or_dash(&s.mdns)),
        field(&t!("current"), current),
        Line::raw(""),
    ]
}

/// The addresses of each interface, the whole machine first.
fn by_link<T>(items: impl Iterator<Item = (Link, T)>) -> BTreeMap<Link, Vec<T>> {
    let mut map: BTreeMap<Link, Vec<T>> = BTreeMap::new();
    for (link, item) in items {
        map.entry(link).or_default().push(item);
    }
    map
}

fn server_lines(s: &Snapshot) -> Vec<Line<'static>> {
    let mut lines = vec![heading(&t!("servers_title"))];
    if s.servers.is_empty() {
        lines.push(muted(&format!("  {}", t!("no_servers"))));
    }
    for (link, addresses) in by_link(s.servers.iter().map(|x| (x.link, x.address))) {
        lines.push(field(&s.link_name(link), join(&addresses)));
    }
    if !s.fallback.is_empty() {
        lines.push(field(&t!("fallback"), join(&s.fallback)));
    }
    lines.push(Line::raw(""));
    lines
}

fn join(addresses: &[IpAddr]) -> String {
    addresses
        .iter()
        .map(IpAddr::to_string)
        .collect::<Vec<_>>()
        .join("  ")
}

fn domain_lines(s: &Snapshot) -> Vec<Line<'static>> {
    let mut lines = vec![heading(&t!("domains_title"))];
    if s.domains.is_empty() {
        lines.push(muted(&format!("  {}", t!("no_domains"))));
    }
    for (link, domains) in by_link(s.domains.iter().map(|d| (d.link, d))) {
        let text: Vec<String> = domains
            .iter()
            .map(|d| {
                if d.route_only {
                    format!("~{}", d.name.trim_start_matches('~'))
                } else {
                    d.name.clone()
                }
            })
            .collect();
        lines.push(field(&s.link_name(link), text.join("  ")));
    }
    lines.push(Line::raw(""));
    lines
}

fn hit_rate(cache: Cache) -> String {
    let asked = cache.hits + cache.misses;
    if asked == 0 {
        return "-".to_owned();
    }
    let percent = u128::from(cache.hits) * 100 / u128::from(asked);
    format!("{percent} %")
}

fn statistics_lines(s: &Snapshot) -> Vec<Line<'static>> {
    let (now, total) = s.transactions;
    let d = s.dnssec_verdicts;
    vec![
        heading(&t!("statistics_title")),
        field(
            &t!("cache"),
            t!(
                "cache_value",
                size = s.cache.size,
                hits = s.cache.hits,
                misses = s.cache.misses,
                rate = hit_rate(s.cache)
            )
            .into_owned(),
        ),
        field(
            &t!("questions"),
            t!("questions_value", now = now, total = total).into_owned(),
        ),
        field(
            &t!("verdicts"),
            t!(
                "verdicts_value",
                secure = d.secure,
                insecure = d.insecure,
                bogus = d.bogus,
                indeterminate = d.indeterminate
            )
            .into_owned(),
        ),
        Line::raw(""),
    ]
}

fn lookup_lines(s: &Snapshot, looked: Option<&Result<Answer, String>>) -> Vec<Line<'static>> {
    let mut lines = vec![heading(&t!("lookup_heading"))];
    match looked {
        None => lines.push(muted(&format!("  {}", t!("lookup_none")))),
        Some(Err(reason)) => lines.push(bad(&format!("  {}", t!("lookup_failed", error = reason)))),
        Some(Ok(answer)) => lines.extend(answer_lines(s, answer)),
    }
    lines
}

fn answer_lines(_: &Snapshot, answer: &Answer) -> Vec<Line<'static>> {
    let asked = match &answer.query {
        Query::Name(name) => name.clone(),
        Query::Address(address) => address.to_string(),
    };
    let mut lines = vec![field(&t!("asked"), asked)];
    if let Some(canonical) = &answer.canonical {
        lines.push(field(&t!("canonical"), canonical.clone()));
    }
    if answer.results.is_empty() {
        lines.push(muted(&format!("  {}", t!("no_results"))));
    }
    for result in &answer.results {
        lines.push(Line::styled(
            format!("    {result}"),
            Style::new().fg(palette::good()),
        ));
    }
    lines.push(field(&t!("source"), source_text(answer.from)));
    lines
}

fn source_text(from: Source) -> String {
    let mut parts = vec![
        match from.protocol {
            Protocol::Dns => t!("proto_dns"),
            Protocol::Llmnr => t!("proto_llmnr"),
            Protocol::Mdns => t!("proto_mdns"),
        }
        .into_owned(),
    ];
    for (on, key) in [
        (from.cache, "from_cache"),
        (from.network, "from_network"),
        (from.local, "from_local"),
        (from.authenticated, "signed"),
        (from.encrypted, "encrypted"),
    ] {
        if on {
            parts.push(t!(key).into_owned());
        }
    }
    parts.join(" \u{b7} ")
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::muted()))
}

fn bad(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::bad()))
}

#[cfg(test)]
mod tests;
